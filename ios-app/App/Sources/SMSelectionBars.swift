import UIKit

struct SelectionBarState: Equatable {
  let key: String
  let index: Int
  let title, name, color, type: String
  let function, conic, point, driver, construction, hidden: Bool
  let autoMark: Bool
  let compassMode: Int
  let dash, width, labelMode: Int
  let beat: Int
  let beatCount: Int
  let onlyCurrent: Bool
  let metrics: [String]
  let reading: String
  let combinations: [String]
  let addingMetric, attaching, playing: Bool
  let paper: MathPaperTheme

  init?(key: String?, curves: [[String: Any]], nodes: [[String: Any]],
        directorCount: Int, currentBeat: Int, metrics: [String], reading: String,
        combinations: [String], addingMetric: Bool, attaching: Bool, playing: Bool, paper: MathPaperTheme) {
    guard let key, let i = Int(key.dropFirst()) else { return nil }
    guard key.hasPrefix("f") || key.hasPrefix("n") else { return nil }
    let curve = key.hasPrefix("f")
    let items = curve ? curves : nodes
    guard items.indices.contains(i) else { return nil }
    let item = items[i]
    self.key = key
    index = i
    title = String(((item[curve ? "raw" : "display"] as? String) ?? (curve ? "曲线" : "对象")).prefix(20))
    name = item["name"] as? String ?? ""
    color = (item["color"] as? String ?? "#2563eb").lowercased()
    type = item["type"] as? String ?? ""
    function = curve && (item["kind"] as? Int ?? 0) == 0
    conic = !curve && item["isConic"] as? Bool == true && !name.isEmpty
    point = item["isPoint"] as? Bool == true
    driver = item["isDriver"] as? Bool == true
    construction = item["layer"] as? String == "construction"
    hidden = item["hidden"] as? Bool == true
    autoMark = item["autoMark"] as? Bool ?? true
    compassMode = item["compassMode"] as? Int ?? 0
    dash = item["dash"] as? Int ?? 0
    width = item["width"] as? Int ?? 2
    labelMode = item["labelMode"] as? Int ?? 0
    let born = item["bornBeat"] as? Int ?? -1
    beat = born >= 0 ? born : currentBeat
    beatCount = construction ? 0 : directorCount
    onlyCurrent = item["onlyCurrentBeat"] as? Bool == true
    self.metrics = metrics
    self.reading = reading
    self.combinations = combinations
    self.addingMetric = addingMetric
    self.attaching = attaching
    self.playing = playing
    self.paper = paper
  }
}

enum SelectionBarAction {
  case close, coordinates, attach, detach, animate, pause, tangent, interval
  case analyze(UInt32, String), derivative, table, conic(String)
  case autoMark, compassMode(Int)
  case moveBeat(Int), onlyCurrent
  case layer, color(String), dash(Int), width(Int), label(Int), rename, visibility, delete
  case edit(String), pin(String), plot(String), multi
}

@MainActor protocol SelectionBarDelegate: AnyObject {
  func selectionBarNeedsLayout()
  func selectionBar(_ state: SelectionBarState, didChoose action: SelectionBarAction)
}

/// Keep the glass fixed while only the controls scroll. The close button stays reachable.
@MainActor class SMSelectionBar: UIView, UIScrollViewDelegate {
  weak var delegate: SelectionBarDelegate?
  private let viewport = UIView()
  private let scroll = UIScrollView()
  private let fade = CAGradientLayer()
  fileprivate let feedback = UIImpactFeedbackGenerator(style: .light)
  private let row = UIStackView()
  private var state: SelectionBarState?
  private var close: UIButton?
  private var contentWidth: CGFloat = 0
  private var showing = false
  var desiredWidth: CGFloat { contentWidth + 8 + (close == nil ? 0 : 40) }
  var accent: UIColor { SFDesignTokens.brandAccent }

  override init(frame: CGRect) {
    super.init(frame: frame)
    isHidden = true
    isOpaque = false
    backgroundColor = .clear
    layer.cornerRadius = 22
    layer.cornerCurve = .continuous
    addSubview(viewport)
    viewport.clipsToBounds = true
    viewport.layer.cornerRadius = 18
    viewport.addSubview(scroll)
    scroll.delegate = self
    scroll.showsHorizontalScrollIndicator = false
    scroll.showsVerticalScrollIndicator = false
    scroll.contentInsetAdjustmentBehavior = .never
    scroll.isDirectionalLockEnabled = true
    scroll.addSubview(row)
    row.spacing = 4
    row.alignment = .center
    fade.startPoint = CGPoint(x: 0, y: 0.5)
    fade.endPoint = CGPoint(x: 1, y: 0.5)
    fade.locations = [0, 0.05, 0.95, 1]
  }

  required init?(coder: NSCoder) { fatalError() }

  func installClose() {
    let b = icon("xmark", "取消选择", .close)
    b.backgroundColor = .quaternarySystemFill
    close = b
    addSubview(b)
  }

  func place(centerX: CGFloat, top: CGFloat, available: CGFloat, visible: Bool) {
    // A spring may still be scaling the bar when the next selection arrives.
    bounds.size = CGSize(width: min(available, desiredWidth), height: 44)
    center = CGPoint(x: centerX, y: top + 22)
    guard showing != visible else { return }
    showing = visible
    isUserInteractionEnabled = visible
    SFMotion.animatePresence(self, show: visible, slideOffsetY: 8)
  }

  func update(_ next: SelectionBarState?) {
    guard next != state else { return }
    let changedObject = state?.key != next?.key
    state = next
    guard let next else { return }
    if changedObject { scroll.contentOffset = .zero }
    rebuild(next, changedObject: changedObject)
  }

  func rebuild(_ model: SelectionBarState, changedObject: Bool = false) {
    row.arrangedSubviews.forEach { $0.removeFromSuperview() }
    populate(model, changedObject: changedObject)
    contentWidth = ceil(row.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize).width)
    setNeedsLayout()
  }

  func populate(_ model: SelectionBarState, changedObject: Bool) {}

  override func layoutSubviews() {
    super.layoutSubviews()
    let width = max(1, bounds.width - 8 - (close == nil ? 0 : 40))
    viewport.frame = CGRect(x: 4, y: 4, width: width, height: 36)
    scroll.frame = viewport.bounds
    row.frame = CGRect(x: 0, y: 0, width: contentWidth, height: 36)
    scroll.contentSize = row.bounds.size
    scroll.isScrollEnabled = width < 820 || contentWidth > width
    if scroll.contentOffset.x > max(0, contentWidth - width) {
      scroll.contentOffset.x = max(0, contentWidth - width)
    }
    close?.frame = CGRect(x: bounds.width - 40, y: 4, width: 36, height: 36)
    updateFade()
  }

  func scrollViewDidScroll(_ scrollView: UIScrollView) { updateFade() }

  private func updateFade() {
    guard contentWidth > viewport.bounds.width else { viewport.layer.mask = nil; return }
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    fade.frame = viewport.bounds
    let solid = UIColor.black.cgColor, edge = UIColor.black.withAlphaComponent(0.15).cgColor
    fade.colors = [scroll.contentOffset.x > 1 ? edge : solid, solid, solid,
                   scroll.bounds.maxX < contentWidth - 1 ? edge : solid]
    viewport.layer.mask = fade
    CATransaction.commit()
  }

  func add(_ view: UIView) { row.addArrangedSubview(view) }

  func separator() {
    let line = UIView()
    line.backgroundColor = .separator
    line.widthAnchor.constraint(equalToConstant: 1 / max(1, traitCollection.displayScale)).isActive = true
    line.heightAnchor.constraint(equalToConstant: 18).isActive = true
    add(line)
  }

  func bind(_ button: UIButton, _ action: SelectionBarAction) {
    button.addAction(UIAction { [weak self] _ in
      guard let self, let state = self.state else { return }
      if SMDisplayPreferences.haptics() { self.feedback.impactOccurred() }
      self.delegate?.selectionBar(state, didChoose: action)
    }, for: .touchUpInside)
  }

  func button(_ title: String, _ action: SelectionBarAction? = nil,
              active: Bool = false, width: CGFloat? = nil, height: CGFloat = 36) -> UIButton {
    let b = SFDesignTokens.button()
    b.titleLabel?.font = .systemFont(ofSize: 12, weight: active ? .semibold : .medium)
    b.setTitle(title, for: .normal)
    b.setTitleColor(active ? SFDesignTokens.brandText : .label, for: .normal)
    b.setTitleColor(.tertiaryLabel, for: .disabled)
    b.layer.cornerRadius = height / 2
    if active {
      b.backgroundColor = accent.withAlphaComponent(0.14)
      b.accessibilityTraits.insert(.selected)
    }
    b.heightAnchor.constraint(equalToConstant: height).isActive = true
    let measured = ceil(b.intrinsicContentSize.width) + 14
    b.widthAnchor.constraint(equalToConstant: width ?? measured).isActive = true
    if let action { bind(b, action) }
    return b
  }

  func icon(_ symbol: String, _ title: String, _ action: SelectionBarAction,
            active: Bool = false, danger: Bool = false) -> UIButton {
    let b = button("", action, active: active, width: 36)
    b.setImage(UIImage(systemName: symbol, withConfiguration: UIImage.SymbolConfiguration(pointSize: 15, weight: .medium)), for: .normal)
    b.tintColor = danger ? .systemRed : active ? accent : .label
    b.accessibilityLabel = title
    b.clipsToBounds = true
    return b
  }

  func group(_ items: [UIView]) {
    let stack = UIStackView(arrangedSubviews: items)
    stack.alignment = .center
    stack.isLayoutMarginsRelativeArrangement = true
    stack.layoutMargins = .init(top: 2, left: 2, bottom: 2, right: 2)
    stack.backgroundColor = .quaternarySystemFill
    stack.layer.cornerRadius = 18
    add(stack)
  }
}

final class SMSelectionMathBar: SMSelectionBar {
  private var expanded = false

  override func populate(_ m: SelectionBarState, changedObject: Bool) {
    if changedObject { expanded = false }
    let free = m.point && m.type == "point"
    let metric = !m.metrics.isEmpty && !free
    let caption = metric ? m.title + (expanded || m.addingMetric ? "  ▴" : "  ▾") : m.title
    let badge = button("", free ? .coordinates : nil, width: ceil((caption as NSString)
      .size(withAttributes: [.font: UIFont.systemFont(ofSize: 12, weight: .medium)]).width) + 36)
    badge.backgroundColor = .quaternarySystemFill
    let dot = UIGraphicsImageRenderer(size: CGSize(width: 10, height: 10)).image { context in
      context.cgContext.setFillColor(MathSVGIcon.colorFromHex(m.color).cgColor)
      context.cgContext.fillEllipse(in: CGRect(x: 0, y: 0, width: 10, height: 10))
    }
    badge.setImage(dot.withRenderingMode(.alwaysOriginal), for: .normal)
    badge.setTitle("  " + caption, for: .normal)
    badge.accessibilityLabel = m.title
    badge.isUserInteractionEnabled = free || metric
    if metric {
      badge.accessibilityHint = "展开或收起算式操作"
      badge.addAction(UIAction { [weak self] _ in
        guard let self else { return }
        if SMDisplayPreferences.haptics() { self.feedback.impactOccurred() }
        self.expanded.toggle()
        self.rebuild(m)
        self.delegate?.selectionBarNeedsLayout()
      }, for: .touchUpInside)
    }
    add(badge)
    let choices: [(String, SelectionBarAction)]
    if m.function {
      choices = [("零点", .analyze(20, "零点")), ("极值", .analyze(21, "极值")), ("导数", .derivative),
                 ("切线", .analyze(22, "切线")), ("积分", .analyze(23, "积分")), ("数值表", .table)]
    } else if m.conic {
      var commands = [("焦点", "Focus"), ("顶点", "Vertex")]
      if m.type != "parabola" { commands.append(("中心", "Center")) }
      if ["hyperbola", "conic"].contains(m.type) { commands.append(("渐近线", "Asymptote")) }
      commands += [("准线", "Directrix"), ("离心率", "Eccentricity")]
      choices = commands.map { ($0.0, .conic($0.1)) }
    } else if free {
      choices = [("改坐标", .coordinates), (m.attaching ? "取消附着" : "附着", .attach)]
    } else if m.point && ["glider", "curvePoint"].contains(m.type) {
      choices = m.driver && !m.playing ? [("脱离", .detach), ("动画", .animate)] : [("脱离", .detach)]
    } else if ["tangent", "dynTangent"].contains(m.type) {
      choices = [("改切点", .tangent)]
    } else if ["area", "dynArea", "areaBetween"].contains(m.type) {
      choices = [("改区间", .interval)]
    } else {
      choices = []
    }
    if !choices.isEmpty || m.playing { separator() }
    for (title, action) in choices { add(button(title, action)) }
    if m.playing { add(button("暂停", .pause, active: true)) }
    if metric && (expanded || m.addingMetric), let first = m.metrics.first {
      separator()
      if m.metrics.count == 1 {
        add(button(m.reading, .edit(first)))
        add(button("显算式", .pin(first)))
        add(button("绘函数", .plot(first)))
      } else {
        for expr in m.combinations { add(button(expr, .pin(expr))) }
      }
      add(button(m.addingMetric ? "结束多选" : "＋ 多选", .multi, active: m.addingMetric))
    }
    if m.beatCount > 0 {
      separator()
      let prev = button("← 提前", .moveBeat(m.beat - 1), height: 32)
      let next = button("推后 →", .moveBeat(m.beat + 1), height: 32)
      prev.isEnabled = (0..<m.beatCount).contains(m.beat - 1)
      next.isEnabled = (0..<m.beatCount).contains(m.beat + 1)
      let current = button("镜 \(m.beat + 1)", active: true, height: 32)
      current.isUserInteractionEnabled = false
      group([prev, current, next])
      add(button("仅本镜", .onlyCurrent, active: m.onlyCurrent))
    }
  }
}

final class SMSelectionStyleBar: SMSelectionBar {
  override func populate(_ m: SelectionBarState, changedObject: Bool) {
    add(button(m.construction ? "转正式" : "转草图", .layer))
    if ["perpendicular","normalBisector","bisector","lineBisector","compass"].contains(m.type) {
      let modes = ["短交弧","完整圆","隐藏痕迹"]
      let next = (m.compassMode+1)%3
      let control = button(modes[m.compassMode], .compassMode(next))
      control.accessibilityHint = "切换为" + modes[next]
      add(control)
    }
    if ["midpoint","perpendicular","normalBisector","footPoint","parallel","reflect","bisector",
        "lineBisector","compass","polygon","poly3","foldPoint"].contains(m.type) {
      add(button("记号", .autoMark, active:m.autoMark))
    }
    let palette = UIStackView()
    for hex in MathCatalog.quickSwatches {
      let swatch = button("", .color(hex), width: 26)
      swatch.accessibilityLabel = "颜色 " + hex
      let selected = m.color == hex
      if selected { swatch.accessibilityTraits.insert(.selected) }
      let ring = UIView(frame: CGRect(x: 0, y: 5, width: 26, height: 26))
      ring.isUserInteractionEnabled = false
      ring.layer.cornerRadius = 13
      ring.backgroundColor = selected ? m.paper.bgColor : .clear
      ring.layer.borderWidth = selected ? 1.6 : 0
      ring.layer.borderColor = accent.resolvedColor(with: traitCollection).cgColor
      let dot = UIView(frame: ring.bounds.insetBy(dx: 3.5, dy: 3.5))
      dot.layer.cornerRadius = 9.5
      dot.layer.borderColor = UIColor.label.withAlphaComponent(m.paper.isDark ? 0.4 : 0.1).resolvedColor(with: traitCollection).cgColor
      dot.layer.borderWidth = 0.5
      dot.backgroundColor = MathSVGIcon.colorFromHex(hex)
      ring.addSubview(dot)
      swatch.addSubview(ring)
      palette.addArrangedSubview(swatch)
    }
    add(palette)
    func segments(_ names: [String], values: [Int], current: Int, width: CGFloat,
                  action: (Int) -> SelectionBarAction) {
      group(zip(names, values).map { name, value in
        button(name, action(value), active: current == value, width: width, height: 32)
      })
    }
    if !m.point {
      segments(["实线", "虚线", "点线", "点划"], values: [0,1,2,3], current: m.dash, width: 37, action: SelectionBarAction.dash)
    }
    segments(["细", "中", "粗", "特粗"], values: [1,2,4,6], current: m.width, width: 32, action: SelectionBarAction.width)
    segments(["隐标", "名称", "数值", "全显"], values: [0,1,2,3], current: m.labelMode, width: 37, action: SelectionBarAction.label)
    separator()
    add(button("重命名", .rename))
    add(icon(m.hidden ? "eye.slash" : "eye", m.hidden ? "显示" : "隐藏", .visibility, active: m.hidden))
    add(icon("trash", "删除", .delete, danger: true))
  }
}
