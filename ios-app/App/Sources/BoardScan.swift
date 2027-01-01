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
  private let haptic = UISelectionFeedbackGenerator()
  private var lastSnappedExtremum: Double?
  private let titleLabel = UILabel()
  private let compareButton = SFDesignTokens.button()
  private let xButton = SFDesignTokens.button()
  private let mode = SFDesignTokens.button()
  private let closeButton = SFDesignTokens.button()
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

  private func styleHeaderPill(_ b: UIButton, circular: Bool = false) {
    b.backgroundColor = UIColor.secondarySystemFill
    b.tintColor = .label
    b.setTitleColor(.label, for: .normal)
    b.titleLabel?.font = .systemFont(ofSize: 12, weight: .medium)
    b.layer.cornerRadius = 14
    b.layer.cornerCurve = .continuous
    b.heightAnchor.constraint(equalToConstant: 28).isActive = true
    if circular {
      b.widthAnchor.constraint(equalToConstant: 28).isActive = true
    } else {
      var cfg = UIButton.Configuration.plain()
      cfg.contentInsets = NSDirectionalEdgeInsets(top: 0, leading: 10, bottom: 0, trailing: 10)
      cfg.baseForegroundColor = .label
      cfg.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
        var out = $0
        out.font = .systemFont(ofSize: 12, weight: .medium)
        return out
      }
      b.configuration = cfg
    }
    b.setContentHuggingPriority(.required, for: .horizontal)
    b.setContentCompressionResistancePriority(.required, for: .horizontal)
  }

  override init(frame: CGRect) {
    super.init(frame: frame)
    isHidden = true
    chart.backgroundColor = .clear
    chart.contentMode = .redraw
    chart.layer.cornerRadius = 22
    chart.layer.cornerCurve = .continuous
    chart.clipsToBounds = true
    chart.paint = { [weak self] ctx in self?.drawGraph(ctx) }
    addSubview(chart)

    titleLabel.font = .systemFont(ofSize: 13, weight: .semibold)
    titleLabel.textColor = .label
    titleLabel.lineBreakMode = .byTruncatingTail
    titleLabel.setContentHuggingPriority(.defaultLow, for: .horizontal)
    titleLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

    styleHeaderPill(compareButton)
    styleHeaderPill(xButton)
    styleHeaderPill(mode)
    styleHeaderPill(closeButton, circular: true)

    compareButton.showsMenuAsPrimaryAction = true
    xButton.showsMenuAsPrimaryAction = true
    xButton.isHidden = true

    mode.configuration?.title = "探究描迹"
    mode.addAction(
      UIAction { [weak self] _ in
        guard let self else { return }
        self.trace.toggle()
        self.mode.configuration?.title = self.trace ? "幽灵全图" : "探究描迹"
        self.seen.removeAll()
        self.chart.setNeedsDisplay()
      }, for: .touchUpInside)

    closeButton.setImage(
      UIImage(systemName: "xmark", withConfiguration: UIImage.SymbolConfiguration(pointSize: 12, weight: .medium)),
      for: .normal)
    closeButton.accessibilityLabel = "关闭"
    closeButton.addAction(UIAction { [weak self] _ in self?.exit?() }, for: .touchUpInside)

    bar.axis = .horizontal
    bar.alignment = .center
    bar.spacing = 6
    bar.distribution = .fill
    bar.isLayoutMarginsRelativeArrangement = true
    bar.layoutMargins = UIEdgeInsets(top: 0, left: 12, bottom: 0, right: 12)
    bar.addArrangedSubview(titleLabel)
    bar.addArrangedSubview(xButton)
    bar.addArrangedSubview(compareButton)
    bar.addArrangedSubview(mode)
    bar.addArrangedSubview(closeButton)
    addSubview(bar)
    menus()
    chart.addGestureRecognizer(UIPanGestureRecognizer(target: self, action: #selector(scrub)))
    chart.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(scrub)))
  }
  required init?(coder: NSCoder) { fatalError() }
  override func layoutSubviews() {
    super.layoutSubviews()
    bar.frame = CGRect(x: 0, y: 8, width: bounds.width, height: 34)
    chart.frame = CGRect(x: 0, y: 44, width: bounds.width, height: max(1, bounds.height - 48))
  }
  func close() {
    main = ""
    titleLabel.text = ""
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
    titleLabel.text = main
    compareButton.configuration?.title = compare.isEmpty ? "＋ 对比" : "对比 ▾"
    xButton.isHidden = horizontal.isEmpty
    xButton.configuration?.title = horizontal.isEmpty ? "横轴 ▾" : "x: \(horizontal) ▾"
    let xMenu = UIMenu(
      title: "横轴",
      children: ([""] + choices).map { v in
        UIAction(
          title: v.isEmpty ? "参数 t" : v,
          state: horizontal == v ? .on : .off
        ) { [weak self] _ in
          guard let self else { return }
          self.horizontal = v
          self.seen.removeAll()
          self.resample?()
        }
      })
    xButton.menu = xMenu
    let compareItems: [UIMenuElement] = ([""] + choices).map { v in
      UIAction(
        title: v.isEmpty ? "取消对比" : v,
        state: compare == v ? .on : .off
      ) { [weak self] _ in
        guard let self else { return }
        self.compare = v
        self.seen.removeAll()
        self.resample?()
      }
    }
    compareButton.menu = UIMenu(children: compareItems + [xMenu])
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
    let legendFont = UIFont.monospacedDigitSystemFont(ofSize: 11.5, weight: .semibold)
    var legendItems = [(Int, CGRect, String, UIColor)]()
    for (i, row) in series.enumerated() {
      let color = i == 0 ? blue : red
      let top = split ? CGFloat(i) * height : 0
      let rect = CGRect(
        x: 46, y: top + 14, width: max(1, bounds.width - 62), height: max(1, height - 42))
      let lo = (split ? row["yMin"] as? Double : mins.min()) ?? -1
      let hi = (split ? row["yMax"] as? Double : maxs.max()) ?? 1
      let ys = (row["ys"] as? [Any] ?? []).map { $0 as? Double }
      guard ys.count == ts.count, xs.count == ts.count else { continue }
      let value = ys[k].map { String(format: "%.2f", $0) } ?? "未定义"
      legendItems.append((i, rect, String((i == 0 ? main : compare).prefix(20)) + " = " + value, color))
      if i == 0 || split {
        let axisColor = UIColor.label.withAlphaComponent(0.28)
        let tickColor = UIColor.label.withAlphaComponent(0.22)
        // Subtle horizontal & vertical reference grid lines
        ctx.setStrokeColor(UIColor.label.withAlphaComponent(0.06).cgColor)
        ctx.setLineWidth(0.5)
        for j in 0...4 {
          let y = rect.minY + CGFloat(j) * rect.height / 4
          ctx.move(to: CGPoint(x: rect.minX, y: y))
          ctx.addLine(to: CGPoint(x: rect.maxX, y: y))
          let tx = rect.minX + CGFloat(j) * rect.width / 4
          ctx.move(to: CGPoint(x: tx, y: rect.minY))
          ctx.addLine(to: CGPoint(x: tx, y: rect.maxY))
        }
        ctx.strokePath()

        // Proper X and Y axes (at zero when in range, else along plot edges) with arrow tips
        let zeroX = (x0 <= 0 && x1 >= 0) ? (rect.minX + (0 - x0) / max(1e-10, x1 - x0) * rect.width) : rect.minX
        let zeroY = (lo <= 0 && hi >= 0) ? (rect.maxY - (0 - lo) / max(1e-10, hi - lo) * rect.height) : rect.maxY
        ctx.setStrokeColor(axisColor.cgColor)
        ctx.setLineWidth(1.0)
        // X axis
        ctx.move(to: CGPoint(x: rect.minX, y: zeroY))
        ctx.addLine(to: CGPoint(x: rect.maxX + 6, y: zeroY))
        ctx.move(to: CGPoint(x: rect.maxX + 2, y: zeroY - 3))
        ctx.addLine(to: CGPoint(x: rect.maxX + 6, y: zeroY))
        ctx.addLine(to: CGPoint(x: rect.maxX + 2, y: zeroY + 3))
        // Y axis
        ctx.move(to: CGPoint(x: zeroX, y: rect.maxY))
        ctx.addLine(to: CGPoint(x: zeroX, y: rect.minY - 6))
        ctx.move(to: CGPoint(x: zeroX - 3, y: rect.minY - 2))
        ctx.addLine(to: CGPoint(x: zeroX, y: rect.minY - 6))
        ctx.addLine(to: CGPoint(x: zeroX + 3, y: rect.minY - 2))
        ctx.strokePath()

        // Ticks and compact numeric labels on both axes
        ctx.setStrokeColor(tickColor.cgColor)
        ctx.setLineWidth(0.8)
        let tickFont = UIFont.monospacedDigitSystemFont(ofSize: 10.5, weight: .medium)
        func drawTickLabel(_ s: String, _ pt: CGPoint) {
          (s as NSString).draw(at: pt, withAttributes: [.font: tickFont, .foregroundColor: UIColor.secondaryLabel])
        }
        for j in 0...4 {
          let frac = CGFloat(j) / 4.0
          let ty = rect.maxY - frac * rect.height
          let valY = lo + Double(frac) * (hi - lo)
          ctx.move(to: CGPoint(x: rect.minX - 3, y: ty))
          ctx.addLine(to: CGPoint(x: rect.minX, y: ty))
          if j == 0 || j == 2 || j == 4 {
            drawTickLabel(String(format: "%.3g", valY), CGPoint(x: 6, y: ty - 6))
          }
          let tx = rect.minX + frac * rect.width
          let valX = x0 + Double(frac) * (x1 - x0)
          ctx.move(to: CGPoint(x: tx, y: rect.maxY))
          ctx.addLine(to: CGPoint(x: tx, y: rect.maxY + 3))
          if j == 0 || j == 2 || j == 4 {
            let lbl = String(format: "%.2g", valX)
            let sz = (lbl as NSString).size(withAttributes: [.font: tickFont])
            drawTickLabel(lbl, CGPoint(x: tx - sz.width / 2, y: rect.maxY + 5))
          }
        }
        ctx.strokePath()
        drawTickLabel(horizontal.isEmpty ? "t" : horizontal, CGPoint(x: rect.maxX + 1, y: zeroY - 16))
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
    // Draw compact translucent legend pill at top-right of each plot rect.
    if split {
      for (_, rect, label, color) in legendItems {
        let size = (label as NSString).size(withAttributes: [.font: legendFont])
        let pw = min(rect.width - 12, size.width + 18)
        let pill = CGRect(x: rect.maxX - pw - 6, y: rect.minY + 6, width: max(1, pw), height: 22)
        let path = UIBezierPath(roundedRect: pill, cornerRadius: 11)
        ctx.setFillColor(UIColor.systemBackground.withAlphaComponent(0.76).cgColor)
        ctx.addPath(path.cgPath)
        ctx.fillPath()
        ctx.setStrokeColor(UIColor.label.withAlphaComponent(0.08).cgColor)
        ctx.setLineWidth(0.5)
        ctx.addPath(path.cgPath)
        ctx.strokePath()
        (label as NSString).draw(
          at: CGPoint(x: pill.minX + 9, y: pill.midY - size.height / 2),
          withAttributes: [.font: legendFont, .foregroundColor: color])
      }
    } else if let firstRect = legendItems.first?.1 {
      let sep = "  ·  "
      let sepSize = (sep as NSString).size(withAttributes: [.font: legendFont])
      var totalW: CGFloat = 18
      let sizes = legendItems.map { ($0.2 as NSString).size(withAttributes: [.font: legendFont]) }
      for (idx, s) in sizes.enumerated() {
        totalW += s.width + (idx > 0 ? sepSize.width : 0)
      }
      let pw = min(firstRect.width - 12, totalW)
      let pill = CGRect(x: firstRect.maxX - pw - 6, y: firstRect.minY + 6, width: max(1, pw), height: 22)
      let path = UIBezierPath(roundedRect: pill, cornerRadius: 11)
      ctx.setFillColor(UIColor.systemBackground.withAlphaComponent(0.76).cgColor)
      ctx.addPath(path.cgPath)
      ctx.fillPath()
      ctx.setStrokeColor(UIColor.label.withAlphaComponent(0.08).cgColor)
      ctx.setLineWidth(0.5)
      ctx.addPath(path.cgPath)
      ctx.strokePath()
      var cx = pill.minX + 9
      for (idx, item) in legendItems.enumerated() {
        if idx > 0 {
          (sep as NSString).draw(
            at: CGPoint(x: cx, y: pill.midY - sepSize.height / 2),
            withAttributes: [.font: legendFont, .foregroundColor: UIColor.tertiaryLabel])
          cx += sepSize.width
        }
        (item.2 as NSString).draw(
          at: CGPoint(x: cx, y: pill.midY - sizes[idx].height / 2),
          withAttributes: [.font: legendFont, .foregroundColor: item.3])
        cx += sizes[idx].width
      }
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
    if g.state == .began || g is UITapGestureRecognizer {
      dragExtrema = extrema
      lastSnappedExtremum = nil
      haptic.prepare()
    }
    if let e = dragExtrema.first(where: { abs($0 - target) < abs(ts[1] - ts[0]) * 1.5 }) {
      target = e
      if lastSnappedExtremum != e {
        lastSnappedExtremum = e
        if SMDisplayPreferences.haptics() { haptic.selectionChanged() }
        haptic.prepare()
      }
    } else {
      lastSnappedExtremum = nil
    }
    if [.ended, .cancelled, .failed].contains(g.state) { lastSnappedExtremum = nil }
    busy = true
    defer { busy = false }
    drive?(target, [.ended, .cancelled, .failed].contains(g.state))
  }
}
