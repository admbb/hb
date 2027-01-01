import UIKit

/// Geometry and function views share one driver. The Rust frame owns the
/// coordinates, evaluated quantities, sweep and critical points.
final class GeometrySurface: UIView {
  var model = GeometryDocument() {
    didSet {
      if oldValue.main != model.main || oldValue.compare != model.compare
        || oldValue.triangle != model.triangle || oldValue.trace != model.trace
      {
        clearTrace()
      }
    }
  }
  var frameData = GeometryFrame()
  var selection: [String] = []
  var highlights: [String] = [] { didSet { setNeedsDisplay() } }
  var denominator: [String] = [] { didSet { setNeedsDisplay() } }
  var visibility = "visible"
  var onPick: ((String) -> Void)?
  var onDrag: ((String, [Double], Bool) -> Void)?
  var onHover: ((String) -> Void)?

  private let ink = UIColor.label
  private let slate = UIColor.secondaryLabel
  private let blue = MathSVGIcon.colorFromHex("#1D4ED8")
  private let red = MathSVGIcon.colorFromHex("#DC2626")
  private var hovered = ""
  private var driver = ""
  private var start = CGPoint.zero
  private var moved = false
  private var trace = [(Double, Double?, Double?)]()
  private var divider: CGFloat {
    model.main.isEmpty ? bounds.width : bounds.width * (1 - min(0.60, max(0.28, model.split)))
  }
  private var origin: CGPoint { CGPoint(x: divider / 2, y: bounds.midY) }
  private var unit: CGFloat { max(1, min(divider, bounds.height) / 10.6) }
  private var margin: Double { model.triangle ? 0.01 : 0.008 }
  private var plotLeft: CGFloat { divider + min(48, (bounds.width - divider) * 0.22) }
  private var plotWidth: CGFloat { max(1, bounds.width - plotLeft - 18) }
  private func plotX(_ t: Double) -> CGFloat {
    plotLeft + plotWidth * (t - margin) / (1 - 2 * margin)
  }
  private var coordinates: [String: CGPoint] {
    frameData.points.compactMapValues { xy in
      guard xy.count >= 2, xy[0].isFinite, xy[1].isFinite else { return nil }
      return CGPoint(x: origin.x + xy[0] * unit, y: origin.y - xy[1] * unit)
    }
  }

  override init(frame: CGRect) {
    super.init(frame: frame)
    backgroundColor = .systemBackground
    contentMode = .redraw
    addGestureRecognizer(UIHoverGestureRecognizer(target: self, action: #selector(hover(_:))))
  }
  required init?(coder: NSCoder) { fatalError("Programmatic view") }

  func clearTrace() {
    trace.removeAll(keepingCapacity: true)
    setNeedsDisplay()
  }

  private func line(
    _ a: CGPoint, _ b: CGPoint, _ color: UIColor, _ width: CGFloat, dash: [CGFloat] = []
  ) {
    let path = UIBezierPath()
    path.move(to: a)
    path.addLine(to: b)
    path.lineCapStyle = .round
    path.lineWidth = width
    if !dash.isEmpty { path.setLineDash(dash, count: dash.count, phase: 0) }
    color.setStroke()
    path.stroke()
  }

  private func dot(_ p: CGPoint, _ radius: CGFloat, _ color: UIColor, ring: UIColor? = nil) {
    let path = UIBezierPath(
      ovalIn: CGRect(x: p.x - radius, y: p.y - radius, width: radius * 2, height: radius * 2))
    color.setFill()
    path.fill()
    if let ring {
      ring.setStroke()
      path.lineWidth = 1.5
      path.stroke()
    }
  }

  private func label(
    _ text: String, _ point: CGPoint, _ color: UIColor, _ size: CGFloat = 11, math: Bool = false,
    width: CGFloat = 160
  ) {
    let font =
      math
      ? UIFont(name: "Georgia-BoldItalic", size: size) ?? .italicSystemFont(ofSize: size)
      : UIFont.monospacedDigitSystemFont(ofSize: size, weight: .medium)
    let style = NSMutableParagraphStyle()
    style.lineBreakMode = .byTruncatingTail
    style.alignment = .center
    let attrs: [NSAttributedString.Key: Any] = [
      .font: font, .foregroundColor: color, .paragraphStyle: style,
    ]
    let rect = CGRect(
      x: point.x - width / 2, y: point.y - font.lineHeight / 2, width: width,
      height: ceil(font.lineHeight) + 2)
    if math {
      var halo = attrs
      halo[.strokeColor] = UIColor.systemBackground
      halo[.strokeWidth] = 18
      (text as NSString).draw(in: rect, withAttributes: halo)
    }
    (text as NSString).draw(in: rect, withAttributes: attrs)
  }

  private var segments: [(String, String, String)] {
    model.triangle
      ? [
        ("PA", "P", "A"), ("PB", "P", "B"), ("PC", "P", "C"), ("PE", "P", "E"), ("PF", "P", "F"),
        ("BC", "B", "C"), ("AB", "A", "B"), ("AC", "A", "C"),
      ]
      : [
        ("PA", "P", "A"), ("PB", "P", "B"), ("PD", "P", "D"), ("DI", "D", "I"), ("PH", "P", "H"),
        ("AB", "A", "B"), ("R", "O", "A"), ("AI", "A", "I"), ("BI", "B", "I"),
      ]
  }
  private var areas: [String] { model.triangle ? ["S△PAB", "S△PAC"] : ["S△PAB"] }
  private func alpha(_ key: String) -> CGFloat {
    guard model.sketch.contains(key) || ["AI", "BI"].contains(key) else { return 1 }
    return visibility == "hidden" ? 0 : (visibility == "ghost" ? 0.25 : 1)
  }
  private func areaPath(_ id: String, _ p: [String: CGPoint]) -> UIBezierPath? {
    guard let a = p["A"], let b = p[id.hasSuffix("B") ? "B" : "C"], let v = p["P"] else {
      return nil
    }
    let path = UIBezierPath()
    path.move(to: a)
    path.addLine(to: b)
    path.addLine(to: v)
    path.close()
    return path
  }

  override func draw(_ rect: CGRect) {
    guard let context = UIGraphicsGetCurrentContext() else { return }
    context.saveGState()
    context.clip(to: CGRect(x: 0, y: 0, width: divider, height: bounds.height))
    drawGeometry(context)
    context.restoreGState()
    if !model.main.isEmpty { drawGraphs(context) }
  }

  private func drawGeometry(_ ctx: CGContext) {
    let p = coordinates
    var anchors = [String: CGPoint]()
    let active = Set(selection + highlights + [hovered] + denominator)
    func color(_ id: String) -> UIColor { denominator.contains(id) ? red : blue }
    for id in areas where active.contains(id) && alpha(id) > 0 {
      guard let path = areaPath(id, p) else { continue }
      color(id).withAlphaComponent(0.12 * alpha(id)).setFill()
      path.fill()
      let corners = ["A", "P", id.hasSuffix("B") ? "B" : "C"].compactMap { p[$0] }
      anchors[id] = CGPoint(
        x: corners.map(\.x).reduce(0, +) / 3, y: corners.map(\.y).reduce(0, +) / 3)
    }
    if !model.triangle, let o = p["O"] {
      let circle = UIBezierPath(
        arcCenter: o, radius: max(0, model.radius * unit), startAngle: 0, endAngle: .pi * 2,
        clockwise: true)
      slate.setStroke()
      circle.lineWidth = 1.4
      circle.stroke()
    }
    for pass in [false, true] {
      for (id, u, v) in segments where active.contains(id) == pass && alpha(id) > 0 {
        guard let a = p[u], let b = p[v] else { continue }
        let construction = model.sketch.contains(id)
        let hint = ["AI", "BI", "R"].contains(id)
        let dashed =
          hint || construction || ["PH", "PD"].contains(id) || (model.triangle && id == "PA")
        let tone =
          pass
          ? color(id)
          : (hint ? UIColor.tertiaryLabel : (dashed || id == "PE" || id == "PF" ? slate : ink))
        ctx.setAlpha(alpha(id))
        line(a, b, tone, pass ? 3.2 : (dashed ? 1.3 : 1.85), dash: dashed && !pass ? [4, 4] : [])
        ctx.setAlpha(1)
        anchors[id] = CGPoint(x: (a.x + b.x) / 2, y: (a.y + b.y) / 2)
      }
    }
    for key in ["H", "E", "F"] {
      guard let v = p[key], let a = p["A"], let b = p["P"] else { continue }
      func offset(_ to: CGPoint) -> CGPoint {
        let scale = 8 / max(1, hypot(to.x - v.x, to.y - v.y))
        return CGPoint(x: (to.x - v.x) * scale, y: (to.y - v.y) * scale)
      }
      let x = offset(a)
      let y = offset(b)
      let corner = CGPoint(x: v.x + x.x + y.x, y: v.y + x.y + y.y)
      let tone = slate.withAlphaComponent(alpha("P" + key))
      line(CGPoint(x: v.x + x.x, y: v.y + x.y), corner, tone, 1)
      line(CGPoint(x: v.x + y.x, y: v.y + y.y), corner, tone, 1)
    }
    if !model.triangle, let a = p["A"], let b = p["B"], let v = p["P"], alpha("∠APB") > 0 {
      let start = atan2(a.y - v.y, a.x - v.x)
      let end = atan2(b.y - v.y, b.x - v.x)
      let diff = atan2(sin(end - start), cos(end - start))
      let path = UIBezierPath(
        arcCenter: v, radius: 26, startAngle: start, endAngle: start + diff, clockwise: diff > 0)
      let hot = active.contains("∠APB")
      (hot ? color("∠APB") : UIColor.tertiaryLabel).withAlphaComponent(alpha("∠APB")).setStroke()
      path.lineWidth = hot ? 2.5 : 1
      path.stroke()
      anchors["∠APB"] = CGPoint(
        x: v.x + 36 * cos(start + diff / 2), y: v.y + 36 * sin(start + diff / 2))
    }
    for (key, spot) in p {
      let connected = ["H": "PH", "E": "PE", "F": "PF", "I": "DI"][key] ?? key
      let opacity = min(alpha(connected), alpha(key))
      if opacity == 0 { continue }
      ctx.setAlpha(opacity)
      let control = ["A", "B", "C"].contains(key)
      let tone = key == "P" ? red : (control ? ink : slate)
      if key == "P" {
        dot(spot, 13, red.withAlphaComponent(0.14))
        dot(spot, 6, red, ring: .systemBackground)
      } else if control {
        dot(spot, 8.5, ink.withAlphaComponent(0.06), ring: ink)
        dot(spot, 3.8, .systemBackground, ring: ink)
      } else {
        dot(spot, 4, tone, ring: .systemBackground)
      }
      let offsets: [String: (CGFloat, CGFloat)] = [
        "A": model.triangle ? (0, -19) : (-16, 12),
        "B": model.triangle ? (-16, 14) : (16, 12), "C": (16, 14),
        "P": model.triangle ? (0, 20) : (16, -16),
        "D": (0, 16), "H": (0, 16), "E": (-14, -9), "F": (14, -9),
      ]
      let shift = offsets[key] ?? (13, -11)
      label(
        key, CGPoint(x: spot.x + shift.0, y: spot.y + shift.1), tone,
        control || key == "P" ? 16 : 14, math: true)
      ctx.setAlpha(1)
    }
    if selection.count > 1 {
      for (i, id) in selection.enumerated() where alpha(id) == 1 {
        if let anchor = anchors[id] {
          dot(anchor, 10, blue, ring: .systemBackground)
          label(String(i + 1), anchor, .white)
        }
      }
    }
  }

  private func drawGraphs(_ ctx: CGContext) {
    let panel = CGRect(x: divider, y: 0, width: bounds.width - divider, height: bounds.height)
    ctx.saveGState()
    defer { ctx.restoreGState() }
    ctx.clip(to: panel)
    UIColor.secondarySystemBackground.withAlphaComponent(0.35).setFill()
    ctx.fill(panel)
    line(CGPoint(x: divider, y: 0), CGPoint(x: divider, y: bounds.height), .separator, 1)
    line(
      CGPoint(x: divider + 1.5, y: bounds.midY - 18),
      CGPoint(x: divider + 1.5, y: bounds.midY + 18), .tertiaryLabel, 3)
    guard let main = frameData.results[model.main], bounds.height > 140 else { return }
    let other = frameData.results[model.compare]
    if model.trace && trace.last?.0 != model.t {
      trace.append((model.t, main.value, other?.value))
      if trace.count > 4096 { trace.removeFirst(512) }
    }
    let dual = other.map { main.dim != $0.dim } ?? false
    let height = (bounds.height - 50) / (dual ? 2 : 1)
    for row in 0..<(dual ? 2 : 1) {
      let top = 50 + CGFloat(row) * height
      let area = CGRect(x: plotLeft, y: top + 36, width: plotWidth, height: max(1, height - 64))
      var series = [(model.main, main, blue)]
      if let other {
        if dual && row == 1 { series = [(model.compare, other, slate)] }
        if !dual { series.append((model.compare, other, slate)) }
      }
      let lo = series.map { $0.1.lo }.min() ?? -1
      let hi = series.map { $0.1.hi }.max() ?? 1
      let span = hi - lo
      guard lo.isFinite, span.isFinite, span > 0 else { continue }
      func y(_ value: Double) -> CGFloat { area.maxY - (value - lo) / span * area.height }
      let rough = max(1e-12, span / 4)
      let base = pow(10.0, floor(log10(rough)))
      let step = ([1.0, 2, 5, 10].first { $0 * base >= rough * 0.75 } ?? 10) * base
      for index in 0..<10 {
        let value = (ceil(lo / step) + Double(index)) * step
        if value > hi { break }
        let sy = y(value)
        guard sy.isFinite else { continue }
        line(CGPoint(x: area.minX, y: sy), CGPoint(x: area.maxX, y: sy), .quaternaryLabel, 1)
        label(
          String(format: "%.3g", value), CGPoint(x: (divider + area.minX) / 2, y: sy), slate, 10,
          width: area.minX - divider - 3)
      }
      line(CGPoint(x: area.minX, y: area.maxY), CGPoint(x: area.maxX, y: area.maxY), .separator, 1)
      let qx = plotX(model.t)
      line(
        CGPoint(x: qx, y: area.minY), CGPoint(x: qx, y: area.maxY), red.withAlphaComponent(0.55), 1,
        dash: [4, 4])
      label(
        String(format: "t = %.3f", model.t),
        CGPoint(x: min(bounds.width - 38, max(divider + 40, qx)), y: area.maxY + 14), red, 11)
      for (n, entry) in series.enumerated() {
        let (name, r, tone) = entry
        let secondary = row == 1 || n == 1
        let clipped = r.ys.contains { v in v.map { $0 < lo || $0 > hi } ?? false }
        let reading = r.value.map { String(format: "%.4g", $0) } ?? "—"
        let note = (r.constant ? " · 定值" : "") + (clipped ? " · 已裁峰" : "")
        label(
          name + " = " + reading + note, CGPoint(x: panel.midX, y: top + 10 + CGFloat(n) * 16),
          tone, 12, math: true, width: panel.width - 14)
        ctx.saveGState()
        ctx.clip(to: area.insetBy(dx: -5, dy: -5))
        if model.trace {
          for point in trace {
            guard let v = secondary ? point.2 : point.1, v >= lo, v <= hi else { continue }
            dot(CGPoint(x: plotX(point.0), y: y(v)), 2.2, tone)
          }
        } else if r.ys.count > 1 {
          let path = UIBezierPath()
          path.lineWidth = secondary ? 1.8 : 2.3
          if n == 1 { path.setLineDash([5, 4], count: 2, phase: 0) }
          var last: CGFloat?
          for (i, v) in r.ys.enumerated() {
            guard let v, v.isFinite, v >= lo - span * 0.4, v <= hi + span * 0.4 else {
              last = nil
              continue
            }
            let point = CGPoint(
              x: area.minX + area.width * CGFloat(i) / CGFloat(r.ys.count - 1), y: y(v))
            if let last, abs(last - point.y) < area.height * 1.5 {
              path.addLine(to: point)
            } else {
              path.move(to: point)
            }
            last = point.y
          }
          tone.setStroke()
          path.stroke()
          for t in r.critical where t.isFinite && t >= 0 && t <= 1 {
            let index = Int(((t - margin) / (1 - 2 * margin) * Double(r.ys.count - 1)).rounded())
            if r.ys.indices.contains(index), let v = r.ys[index], v >= lo && v <= hi {
              dot(CGPoint(x: plotX(t), y: y(v)), 3, .systemBackground, ring: tone)
            }
          }
        }
        if let v = r.value, v >= lo, v <= hi {
          let point = CGPoint(x: qx, y: y(v))
          line(
            CGPoint(x: area.minX, y: point.y), point, tone.withAlphaComponent(0.35), 1,
            dash: [4, 4])
          dot(point, 5.4, secondary ? tone : red, ring: .systemBackground)
        }
        ctx.restoreGState()
      }
    }
  }

  private func hitMetric(_ q: CGPoint) -> String {
    guard q.x < divider else { return "" }
    let p = coordinates
    if !model.triangle, let v = p["P"], alpha("∠APB") > 0,
      (14...34).contains(hypot(v.x - q.x, v.y - q.y))
    {
      return "∠APB"
    }
    var best = CGFloat(13)
    var name = ""
    for (id, u, v) in segments where frameData.metrics[id] != nil && alpha(id) > 0 {
      guard let a = p[u], let b = p[v] else { continue }
      let dx = b.x - a.x
      let dy = b.y - a.y
      let ratio = ((q.x - a.x) * dx + (q.y - a.y) * dy) / max(0.0001, dx * dx + dy * dy)
      let t = min(1, max(0, ratio))
      let distance = hypot(q.x - a.x - dx * t, q.y - a.y - dy * t)
      if distance < best {
        best = distance
        name = id
      }
    }
    if !name.isEmpty { return name }
    return areas.first { alpha($0) > 0 && areaPath($0, p)?.contains(q) == true } ?? ""
  }

  @objc private func hover(_ recognizer: UIHoverGestureRecognizer) {
    let name =
      recognizer.state == .ended || recognizer.state == .cancelled
      ? "" : hitMetric(recognizer.location(in: self))
    if name != hovered {
      hovered = name
      onHover?(name)
      setNeedsDisplay()
    }
  }

  override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
    guard let q = touches.first?.location(in: self) else { return }
    start = q
    moved = false
    driver = ""
    if !model.main.isEmpty && abs(q.x - divider) < 12 {
      driver = "split"
      return
    }
    if q.x >= divider {
      driver = "graph"
      sendDrag(q, false)
    } else {
      let p = coordinates
      for id in ["P", "A", "B", "C"] where alpha(id) == 1 {
        if let v = p[id], hypot(v.x - q.x, v.y - q.y) <= (id == "P" ? 22 : 18) {
          driver = id
          return
        }
      }
    }
  }
  override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
    guard let q = touches.first?.location(in: self) else { return }
    if hypot(start.x - q.x, start.y - q.y) > 3 { moved = true }
    if moved && !driver.isEmpty { sendDrag(q, false) }
  }
  override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
    defer { driver = "" }
    guard let q = touches.first?.location(in: self) else { return }
    if driver == "graph" || (!driver.isEmpty && moved) {
      sendDrag(q, true)
    } else if !moved && driver != "split" {
      onPick?(hitMetric(q))
    }
  }
  override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
    if !driver.isEmpty && (moved || driver == "graph") {
      sendDrag(touches.first?.location(in: self) ?? start, true)
    }
    driver = ""
  }
  private func sendDrag(_ q: CGPoint, _ ended: Bool) {
    switch driver {
    case "graph":
      var x = min(1, max(0, (q.x - plotLeft) / plotWidth))
      let targets = [model.main, model.compare].flatMap { frameData.results[$0]?.critical ?? [] }
      if let t = targets.min(by: { abs(plotX($0) - q.x) < abs(plotX($1) - q.x) }),
        abs(plotX(t) - q.x) <= 6
      {
        x = min(1, max(0, (t - margin) / (1 - 2 * margin)))
      }
      onDrag?(driver, [x, 0], ended)
    case "split": onDrag?(driver, [min(0.60, max(0.28, 1 - q.x / max(1, bounds.width))), 0], ended)
    default: onDrag?(driver, [(q.x - origin.x) / unit, (origin.y - q.y) / unit], ended)
    }
  }
}
