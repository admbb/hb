import UIKit

@MainActor final class ConstructionPalette: UIVisualEffectView {
  private let row = UIStackView()
  private let slider = UISlider()
  private let readout = UILabel()
  var playing: ((Bool) -> Void)?
  private var link: CADisplayLink? { didSet { playing?(link != nil) } }
  private var start: CFTimeInterval?
  private var changed = false
  private var drive: ((Double, Bool) -> Void)?

  init() {
    super.init(effect: SFDesignTokens.makeGlassEffect())
    layer.cornerRadius = 19
    clipsToBounds = true
    row.spacing = 5
    row.alignment = .center
    contentView.addSubview(row)
    slider.maximumValue = 180
    slider.accessibilityLabel = "翻折角度"
    slider.addTarget(self, action: #selector(scrub), for: .valueChanged)
    slider.addTarget(
      self, action: #selector(finish), for: [.touchUpInside, .touchUpOutside, .touchCancel])
    slider.widthAnchor.constraint(equalToConstant: 170).isActive = true
    readout.font = .monospacedDigitSystemFont(ofSize: 14, weight: .semibold)
    readout.widthAnchor.constraint(equalToConstant: 42).isActive = true
  }
  required init?(coder: NSCoder) { fatalError() }

  var preview: ((String?, [Int]) -> Void)?
  private var actions: [UIHoverGestureRecognizer: (String, [Int])] = [:]
  private weak var active: UIHoverGestureRecognizer?

  @objc private func hover(_ g: UIHoverGestureRecognizer) {
    guard let (tool, ids) = actions[g] else { return }
    if g.state == .began {
      active = g
      preview?(tool, ids)
    } else if (g.state == .ended || g.state == .cancelled) && active === g {
      active = nil
      preview?(nil, [])
    }
  }

  private func button(_ title: String, action: (String,[Int])? = nil, _ handler: @escaping () -> Void) {
    var config = UIButton.Configuration.plain()
    config.title = title
    config.contentInsets = .init(top: 4, leading: 6, bottom: 4, trailing: 6)
    config.titleTextAttributesTransformer = .init { attr in
      var a = attr
      a.font = .systemFont(ofSize: 14, weight: .semibold)
      return a
    }
    let button = UIButton(configuration: config, primaryAction: UIAction { _ in handler() })
    if let action {
      let g = UIHoverGestureRecognizer(target: self, action: #selector(hover(_:)))
      g.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.pencil.rawValue)]
      button.addGestureRecognizer(g)
      actions[g] = action
    }
    row.addArrangedSubview(button)
  }

  func dismiss() {
    if active != nil { preview?(nil, []) }
    active = nil
    actions.removeAll()
    finish()
    drive = nil
    removeFromSuperview()
    row.arrangedSubviews.forEach { $0.removeFromSuperview() }
  }

  func place(in host: UIView, at point: CGPoint) {
    host.addSubview(self)
    let width = min(
      host.bounds.width - 16,
      row.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize).width + 16)
    frame = CGRect(
      x: max(8, min(point.x - width / 2, host.bounds.width - width - 8)),
      y: max(8, min(point.y - 67, host.bounds.height - 46)), width: width, height: 38)
    row.frame = bounds.insetBy(dx: 8, dy: 0)
  }

  func offer(_ a: BoardFields, _ b: BoardFields, perform: @escaping (String, [Int]) -> Void) -> Bool
  {
    dismiss()
    func kind(_ item: BoardFields) -> String {
      for key in ["Point", "Line", "Circle", "Poly"] where item["is" + key] as? Bool == true {
        return key
      }
      return ""
    }
    guard let i = a["index"] as? Int, let j = b["index"] as? Int, i != j else { return false }
    let (x, y) = (kind(a), kind(b))
    func add(_ title: String, _ tool: String, _ first: String) {
      let ids = x == first ? [i,j] : [j,i]
      button(title, action: (tool, ids)) { perform(tool, ids) }
    }
    switch [x, y].sorted().joined() {
    case "LinePoint":
      add("垂线", "perpendicular", "Line")
      add("平行线", "parallel", "Line")
      add("对称点", "reflect", "Point")
      add("点线距", "pointDistance", "Point")
    case "LineLine":
      add("交点", "intersection", "Line")
      add("角平分线", "lineBisector", "Line")
      add("测夹角", "lineAngle", "Line")
    case "PointPoint":
      add("中点", "midpoint", "Point")
      add("垂直平分线", "normalBisector", "Point")
      add("以之为直径作圆", "diameter", "Point")
    case "CirclePoint":
      add("过点作切线", "contact", "Point")
      add("圆心连线", "centerJoin", "Point")
    case "CircleCircle":
      add("交点", "intersection", "Circle")
      add("公切线", "tangents", "Circle")
      add("连心线", "centerPair", "Circle")
    case "LinePoly": add("翻折", "fold", "Poly")
    default: return false
    }
    return true
  }

  func triangle(_ vertices: [Int], perform: @escaping (String,[Int]) -> Void) {
    dismiss()
    for (name, tool) in [("外接圆","circumcircle"),("内切圆","incircle")] {
      button(name, action: (tool, vertices)) { perform(tool, vertices) }
    }
  }

  func fold(angle: Double, drive: @escaping (Double, Bool) -> Void) {
    dismiss()
    self.drive = drive
    slider.value = Float(angle)
    readout.text = String(format: "%.0f°", angle)
    button("播放") { [weak self] in self?.play() }
    row.addArrangedSubview(slider)
    row.addArrangedSubview(readout)
    button("完成") { [weak self] in self?.dismiss() }
  }

  private func play() {
    if link != nil {
      finish()
      return
    }
    let clock = CADisplayLink(target: self, selector: #selector(step))
    clock.preferredFramesPerSecond = window?.screen.maximumFramesPerSecond ?? 60
    clock.add(to: .main, forMode: .common)
    link = clock
  }
  @objc private func step(_ clock: CADisplayLink) {
    guard window != nil, window?.windowScene?.activationState == .foregroundActive else {
      finish()
      return
    }
    if start == nil { start = clock.timestamp }
    slider.value = Float(min(180, (clock.timestamp - (start ?? 0)) * 60))
    updateAngle()
    if slider.value >= 180 { finish() }
  }
  @objc private func scrub() {
    if link != nil { finish() }
    for target: Float in [0, 90, 180] where abs(slider.value - target) < 3 { slider.value = target }
    updateAngle()
  }
  private func updateAngle() {
    changed = true
    readout.text = String(format: "%.0f°", slider.value)
    drive?(Double(slider.value), false)
  }
  @objc private func finish() {
    link?.invalidate()
    if link != nil { link = nil }
    start = nil
    if changed {
      changed = false
      drive?(Double(slider.value), true)
    }
  }
}
