import UIKit
import MetalKit

/// Noninteractive overlays in plot coordinates. The loupe reuses the current Metal frame.
@MainActor final class PencilAssist: UIView {
  private let badge = UILabel()
  private let lens = CAMetalLayer()
  private let crosshair = CAShapeLayer()
  private var pending: DispatchWorkItem?
  private var origin = CGPoint.zero
  private var tip = CGPoint.zero
  private var aim: CGPoint? {
    didSet {
      guard oldValue != aim else { return }
      for p in [oldValue,aim].compactMap({ $0 }) {
        setNeedsDisplay(CGRect(x:p.x-18,y:p.y-18,width:36,height:36))
      }
    }
  }
  private var ghost: UIBezierPath?
  private var lastPick: BoardFields?
  private var lastTime = 0.0
  private var revision: UInt64 = 0
  private let blue = UIColor.systemBlue

  init() {
    super.init(frame: .zero)
    isUserInteractionEnabled = false
    isOpaque = false
    backgroundColor = .clear
    autoresizingMask = [.flexibleWidth, .flexibleHeight]
    layer.zPosition = 20
    badge.font = .systemFont(ofSize: 13, weight: .semibold)
    badge.textColor = .white
    badge.backgroundColor = .systemBlue
    badge.layer.cornerRadius = 11
    badge.clipsToBounds = true
    badge.isHidden = true
    addSubview(badge)
    lens.bounds = CGRect(x: 0, y: 0, width: 140, height: 140)
    lens.cornerRadius = 70
    lens.masksToBounds = true
    lens.borderWidth = 2
    lens.borderColor = blue.cgColor
    lens.isHidden = true
    lens.pixelFormat = .bgra8Unorm
    layer.addSublayer(lens)
    crosshair.frame = lens.bounds
    crosshair.strokeColor = blue.cgColor
    crosshair.fillColor = UIColor.clear.cgColor
    crosshair.lineWidth = 1.5
    lens.addSublayer(crosshair)
  }
  required init?(coder: NSCoder) { fatalError() }

  func take(_ point: CGPoint, revision: UInt64) -> BoardFields? {
    defer { clear() }
    guard self.revision == revision, CACurrentMediaTime() - lastTime < 0.24,
      hypot(tip.x - point.x, tip.y - point.y) < 10 else { return nil }
    return lastPick
  }

  func clear(keepPick: Bool = false) {
    if !keepPick { lastPick = nil }
    if keepPick && aim != nil { lastTime = CACurrentMediaTime() }
    aim = nil
    badge.isHidden = true
    hideLens()
  }

  func markLockedPoint(_ point: CGPoint, plot: PlotSurface) {
    clear()
    aim = screen(point.x, point.y, plot)
  }

  private func hideLens() {
    pending?.cancel()
    pending = nil
    lens.isHidden = true
  }

  private func screen(_ x: CGFloat, _ y: CGFloat, _ plot: PlotSurface) -> CGPoint {
    CGPoint(x: bounds.midX + (x - plot.centerWorld.x) * plot.zoom,
            y: bounds.midY - (y - plot.centerWorld.y) * plot.zoom)
  }

  func track(_ loc: CGPoint, result: BoardFields, plot: PlotSurface) {
    tip = loc
    lastTime = CACurrentMediaTime()
    revision = plot.session.revision
    lastPick = result["target"] as? BoardFields
    if let p = lastPick, let x = p["x"] as? Double, let y = p["y"] as? Double {
      let q = screen(x, y, plot)
      aim = q
      badge.text = "  " + (p["label"] as? String ?? "点") + "  "
      let w = ceil(badge.intrinsicContentSize.width)
      badge.frame = CGRect(x: min(max(4,q.x-w/2),bounds.width-w-4),
                           y: q.y > 46 ? q.y-41 : q.y+16, width: w, height: 24)
      badge.isHidden = false
    } else {
      aim = nil
      badge.isHidden = true
    }
    guard result["crowded"] as? Bool == true, min(bounds.width,bounds.height) > 200 else {
      hideLens()
      return
    }
    if !lens.isHidden { positionLens(); return }
    if pending != nil && hypot(origin.x-loc.x,origin.y-loc.y) < 12 { return }
    hideLens()
    origin = loc
    let task = DispatchWorkItem { [weak self, weak plot] in
      guard let self, let plot, plot.window != nil, self.pending != nil else { return }
      self.lens.device = plot.device
      self.lens.drawableSize = CGSize(width: 280, height: 280)
      self.positionLens()
      self.lens.isHidden = false
      plot.refresh()
    }
    pending = task
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.35, execute: task)
  }

  private func positionLens() {
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    defer { CATransaction.commit() }
    let x = tip.x + (tip.x+174 < bounds.width ? 100 : -100)
    let y = tip.y + (tip.y > 174 ? -100 : 100)
    lens.position = CGPoint(x: min(bounds.width-74,max(74,x)), y: min(bounds.height-74,max(74,y)))
    let q = aim ?? tip
    let center = CGPoint(x: 70+(q.x-tip.x)*2.5, y: 70+(q.y-tip.y)*2.5)
    crosshair.path = reticle(center).cgPath
  }

  func magnify(_ cmd: MTLCommandBuffer, _ pipes: BoardPipelines, _ theme: MathPaperTheme,
               _ fills: MTLBuffer, _ fillCount: Int32, _ strokes: MTLBuffer, _ count: Int32) {
    guard !lens.isHidden, let drawable = lens.nextDrawable() else { return }
    let scale = lens.drawableSize.width / lens.bounds.width * 2.5
    let viewport = MTLViewport(originX: 140-tip.x*scale, originY: 140-tip.y*scale,
      width: bounds.width*scale, height: bounds.height*scale, znear: 0, zfar: 1)
    if pipes.encode(cmd, drawable.texture, bounds, theme, fills, fillCount, strokes, count, viewport: viewport) {
      cmd.present(drawable)
    }
  }

  func preview(_ paths: [[Double]], plot: PlotSurface) {
    clear()
    let path = UIBezierPath()
    for row in paths where row.count >= 3 {
      let a = screen(row[1],row[2],plot)
      switch row[0] {
      case 0:
        path.append(UIBezierPath(ovalIn: CGRect(x:a.x-6,y:a.y-6,width:12,height:12)))
      case 1,2:
        guard row.count >= 5 else { continue }
        let b = screen(row[3],row[4],plot)
        if row[0] == 1 { path.move(to:a); path.addLine(to:b); continue }
        let len = hypot(b.x-a.x,b.y-a.y)
        guard len > 1e-8 else { continue }
        let dx = (b.x-a.x)/len, dy = (b.y-a.y)/len
        let t = (bounds.midX-a.x)*dx + (bounds.midY-a.y)*dy
        let span = hypot(bounds.width,bounds.height)
        path.move(to: CGPoint(x:a.x+(t-span)*dx,y:a.y+(t-span)*dy))
        path.addLine(to: CGPoint(x:a.x+(t+span)*dx,y:a.y+(t+span)*dy))
      case 3:
        guard row.count >= 4 else { continue }
        let r = row[3]*plot.zoom
        path.append(UIBezierPath(ovalIn: CGRect(x:a.x-r,y:a.y-r,width:2*r,height:2*r)))
      case 4:
        path.move(to:a)
        for i in stride(from:3,to:row.count-1,by:2) { path.addLine(to:screen(row[i],row[i+1],plot)) }
        path.close()
      case 5:
        guard row.count == 5 else { continue }
        let start = -row[3], end = start-row[4]
        path.move(to: CGPoint(x:a.x+32*cos(start), y:a.y+32*sin(start)))
        path.addArc(withCenter:a,radius:32,startAngle:start,endAngle:end,clockwise:end>start)
      default: break
      }
    }
    ghost = paths.isEmpty ? nil : path
    setNeedsDisplay()
  }

  private func reticle(_ p: CGPoint) -> UIBezierPath {
    let path = UIBezierPath(ovalIn:CGRect(x:p.x-9,y:p.y-9,width:18,height:18))
    for v in [CGPoint(x:1,y:0),CGPoint(x:0,y:1),CGPoint(x:-1,y:0),CGPoint(x:0,y:-1)] {
      path.move(to:CGPoint(x:p.x+5*v.x,y:p.y+5*v.y))
      path.addLine(to:CGPoint(x:p.x+14*v.x,y:p.y+14*v.y))
    }
    return path
  }
  override func draw(_ rect: CGRect) {
    if let ghost {
      ghost.setLineDash([6,5], count:2, phase:0)
      ghost.lineCapStyle = .round
      ghost.lineWidth = 2.4
      blue.withAlphaComponent(0.68).setStroke()
      ghost.stroke()
    }
    if let p = aim {
      let path = reticle(p)
      UIColor.white.withAlphaComponent(0.88).setStroke()
      path.lineWidth = 4
      path.stroke()
      blue.setStroke()
      path.lineWidth = 2
      path.stroke()
      blue.setFill()
      UIBezierPath(ovalIn:CGRect(x:p.x-2,y:p.y-2,width:4,height:4)).fill()
    }
  }
}
