import UIKit

final class BoardScan: UIView {
  var main = ""
  var compare = "" { didSet { if compare != oldValue { menus() } } }
  var horizontal = "" { didSet { if horizontal != oldValue { menus() } } }
  var open: Bool { !main.isEmpty }
  var drive: ((Double, Bool) -> Void)?
  var resample: (() -> Void)?
  var exit: (() -> Void)?
  var choices = [String]() { didSet { if choices != oldValue { menus() } } }
  private var trace = false
  private var seen = Set<Int>()
  private var ts = [Double]()
  private var xs = [Double?]()
  private var current = 0.0
  private var monotonic = true
  private var paths = [[CGPoint?]]()
  private var extrema = [Double]()
  private var busy = false
  private var dragExtrema = [Double]()
  private let compareButton = UIButton(type: .system)
  private let xButton = UIButton(type: .system)
  private let mode = UIButton(type: .system)
  private let bar = UIStackView()
  private let chart = Chart()
  private var series = [BoardFields]()
  private var split = false
  var sampleCount: Int { series.isEmpty ? 0 : ts.count }
  var hasTwoTracks: Bool { split && series.count == 2 }

  private final class Chart: UIView {
    var paint: ((CGContext) -> Void)?
    override func draw(_ rect: CGRect) {
      if let ctx = UIGraphicsGetCurrentContext() { paint?(ctx) }
    }
  }

  override init(frame: CGRect) {
    super.init(frame: frame)
    isHidden = true
    chart.backgroundColor = .clear
    chart.contentMode = .redraw
    chart.paint = { [weak self] ctx in self?.drawGraph(ctx) }
    addSubview(chart)
    let close = UIButton(type: .system)
    close.setTitle("关闭", for: .normal)
    close.addAction(UIAction { [weak self] _ in self?.exit?() }, for: .touchUpInside)
    mode.setTitle("探究描迹", for: .normal)
    mode.addAction(
      UIAction { [weak self] _ in
        guard let self else { return }
        self.trace.toggle()
        self.mode.setTitle(self.trace ? "幽灵全图" : "探究描迹", for: .normal)
        self.seen.removeAll()
        self.chart.setNeedsDisplay()
      }, for: .touchUpInside)
    for b in [compareButton, xButton, mode, close] {
      b.titleLabel?.font = .systemFont(ofSize: 13, weight: .medium)
      b.titleLabel?.adjustsFontSizeToFitWidth = true
      bar.addArrangedSubview(b)
    }
    compareButton.showsMenuAsPrimaryAction = true
    xButton.showsMenuAsPrimaryAction = true
    bar.distribution = .fillEqually
    addSubview(bar)
    chart.addGestureRecognizer(UIPanGestureRecognizer(target: self, action: #selector(scrub)))
    chart.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(scrub)))
  }
  required init?(coder: NSCoder) { fatalError() }
  override func layoutSubviews() {
    super.layoutSubviews()
    bar.frame = CGRect(x: 8, y: 4, width: bounds.width - 16, height: 40)
    chart.frame = CGRect(x: 0, y: 46, width: bounds.width, height: max(1, bounds.height - 50))
  }
  func close() {
    main = ""
    reset()
    isHidden = true
  }
  func reset() {
    compare = ""
    horizontal = ""
    seen.removeAll()
    menus()
  }

  private func menus() {
    compareButton.setTitle(compare.isEmpty ? "＋ 对比" : "对比 ▾", for: .normal)
    xButton.setTitle("横轴 ▾", for: .normal)
    for (i, b) in [compareButton, xButton].enumerated() {
      b.menu = UIMenu(
        children: ([""] + choices).map { v in
          UIAction(
            title: v.isEmpty ? (i == 0 ? "取消对比" : "参数 t") : v,
            state: (i == 0 ? compare : horizontal) == v ? .on : .off
          ) { [weak self] _ in
            guard let self else { return }
            if i == 0 { self.compare = v } else { self.horizontal = v }
            self.seen.removeAll()
            self.resample?()
          }
        })
    }
  }

  func display(_ result: BoardFields, dimensions: [String]) {
    ts = result["ts"] as? [Double] ?? []
    xs = (result["xs"] as? [Any] ?? []).map { $0 as? Double }
    current = result["currentT"] as? Double ?? 0
    monotonic = result["monotonic"] as? Bool ?? true
    split = !compare.isEmpty && Set(dimensions).count > 1
    series = Array((result["series"] as? [BoardFields] ?? []).prefix(compare.isEmpty ? 1 : 2))
    extrema = (series.first?["extrema"] as? [[Double]] ?? []).compactMap { $0.first }
    if let a = ts.first, let b = ts.last, b > a {
      let fraction = min(1, max(0, (current - a) / (b - a)))
      seen.insert(Int(100 * fraction))
    }
    chart.setNeedsDisplay()
  }

  private func drawGraph(_ ctx: CGContext) {
    paths = []
    let blue = MathSVGIcon.colorFromHex("#1D4ED8")
    let red = MathSVGIcon.colorFromHex("#DC2626")
    func text(_ s: String, _ x: CGFloat, _ y: CGFloat, _ c: UIColor) {
      (s as NSString).draw(
        at: CGPoint(x: x, y: y),
        withAttributes: [
          .font: UIFont.monospacedDigitSystemFont(ofSize: 12, weight: .medium), .foregroundColor: c,
        ])
    }
    let x = xs.compactMap { $0 }
    guard let x0 = x.min(), let x1 = x.max(), let first = ts.first, let last = ts.last,
      last > first,
      let k = ts.indices.min(by: { abs(ts[$0] - current) < abs(ts[$1] - current) })
    else {
      text("暂无可用采样", 20, 20, .secondaryLabel)
      return
    }
    let mins = series.compactMap { $0["yMin"] as? Double }
    let maxs = series.compactMap { $0["yMax"] as? Double }
    let height = chart.bounds.height / (split ? 2 : 1)
    for (i, row) in series.enumerated() {
      let color = i == 0 ? blue : red
      let top = split ? CGFloat(i) * height : 0
      let rect = CGRect(
        x: 44, y: top + 54, width: max(1, bounds.width - 60), height: max(1, height - 94))
      let lo = (split ? row["yMin"] as? Double : mins.min()) ?? -1
      let hi = (split ? row["yMax"] as? Double : maxs.max()) ?? 1
      let ys = (row["ys"] as? [Any] ?? []).map { $0 as? Double }
      guard ys.count == ts.count, xs.count == ts.count else { continue }
      let value = ys[k].map { String(format: "%.4g", $0) } ?? "未定义"
      text(
        String((i == 0 ? main : compare).prefix(22)) + " = " + value, 16,
        top + CGFloat(split ? 0 : i) * 20 + 5, color)
      if i == 0 || split {
        text(String(format: "%.3g", hi), 4, rect.minY, .secondaryLabel)
        text(String(format: "%.3g", lo), 4, rect.maxY - 14, .secondaryLabel)
        text(horizontal.isEmpty ? "t" : horizontal, rect.midX, rect.maxY + 8, .label)
        ctx.setStrokeColor(UIColor.systemGray4.cgColor)
        ctx.setLineWidth(0.6)
        for j in 0...4 {
          let y = rect.minY + CGFloat(j) * rect.height / 4
          ctx.move(to: CGPoint(x: rect.minX, y: y))
          ctx.addLine(to: CGPoint(x: rect.maxX, y: y))
        }
        ctx.strokePath()
      }
      let points: [CGPoint?] = ts.indices.map { j in
        guard let x = xs[j], let y = ys[j] else { return nil }
        let px = rect.minX + (x - x0) / max(1e-10, x1 - x0) * rect.width
        let py = rect.maxY - (y - lo) / max(1e-10, hi - lo) * rect.height
        return px.isFinite && py.isFinite ? CGPoint(x: px, y: py) : nil
      }
      paths.append(points)
      ctx.saveGState()
      ctx.clip(to: rect.insetBy(dx: -2, dy: -2))
      ctx.setStrokeColor(color.cgColor)
      ctx.setLineWidth(2.2)
      if i == 1 && !split { ctx.setLineDash(phase: 0, lengths: [6, 4]) }
      var prev: CGPoint?
      for (j, p) in points.enumerated() {
        guard let p, !trace || seen.contains(Int(100 * (ts[j] - first) / (last - first))) else {
          prev = nil
          continue
        }
        if let a = prev, abs(a.y - p.y) < rect.height {
          ctx.addLine(to: p)
        } else {
          ctx.move(to: p)
        }
        prev = p
      }
      ctx.strokePath()
      ctx.setLineDash(phase: 0, lengths: [])
      if i == 0 {
        for t in extrema {
          guard let idx = ts.indices.min(by: { abs(ts[$0] - t) < abs(ts[$1] - t) }),
            let pt = points[idx]
          else { continue }
          ctx.strokeEllipse(in: CGRect(x: pt.x - 3, y: pt.y - 3, width: 6, height: 6))
        }
      }
      if let p = points[k] {
        ctx.setLineWidth(1)
        ctx.move(to: CGPoint(x: p.x, y: rect.minY))
        ctx.addLine(to: CGPoint(x: p.x, y: rect.maxY))
        ctx.strokePath()
        ctx.setFillColor(color.cgColor)
        ctx.fillEllipse(in: CGRect(x: p.x - 4, y: p.y - 4, width: 8, height: 8))
      }
      ctx.restoreGState()
    }
  }

  @objc private func scrub(_ g: UIGestureRecognizer) {
    guard !busy, let path = paths.first, path.count == ts.count, path.count > 1 else { return }
    let p = g.location(in: chart)
    var best = CGFloat.infinity
    var target = current
    for j in 1..<path.count {
      guard let a = path[j - 1], let b = path[j] else { continue }
      let dx = b.x - a.x
      let dy = monotonic ? 0 : b.y - a.y
      let u = min(1, max(0, ((p.x - a.x) * dx + (p.y - a.y) * dy) / max(1e-10, dx * dx + dy * dy)))
      let dist = hypot(a.x + dx * u - p.x, monotonic ? 0 : a.y + dy * u - p.y)
      if dist < best {
        best = dist
        target = ts[j - 1] + u * (ts[j] - ts[j - 1])
      }
    }
    if g.state == .began || g is UITapGestureRecognizer { dragExtrema = extrema }
    if let e = dragExtrema.first(where: { abs($0 - target) < abs(ts[1] - ts[0]) * 1.5 }) {
      target = e
    }
    busy = true
    defer { busy = false }
    drive?(target, [.ended, .cancelled, .failed].contains(g.state))
  }
}
