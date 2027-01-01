import UIKit

@MainActor final class SMBrandPopoverView: UIControl {
  struct State: Equatable {
    let workspace: String
    let autoMark: Bool
    let compassMode: Int
    let grid, snap, axes, degrees, exact, dual: Bool
    let paper: MathPaperTheme
    let sketch: Bool
    let visibility: String
    let onlyBeat, hasBeats, directing, sandbox, canInsert, canRead, canUndoCard: Bool
  }

  enum Action {
    case marks, compass(Int)
    case workspace(String), grid, snap, axes, angle, exact, dual
    case zoomOut, zoomIn, origin, fit, hide, paper(MathPaperTheme)
    case sketch, visibility(String), split, onlyBeat, director, clearDirector
    case save, open, export(Bool?), movie, tikz, handouts, readCard, undoCard
    case demo(MathDemoTemplate), layers, settings, clear
  }

  private enum Page { case home, export, demos }
  private var page = Page.home
  private var geometry = false
  private var model: State
  private let performAction: (Action) -> Void
  private let chrome = SMBoardChrome()
  private let card = UIView()
  private let scroll = UIScrollView()
  private let body = UIStackView()
  private let blue = SFDesignTokens.brandAccent
  private var homeOffset: CGFloat = 0
  private weak var anchor: UIView?

  init(in host: UIView, anchor: UIView, model: State, action: @escaping (Action) -> Void) {
    self.anchor = anchor
    self.model = model
    performAction = action
    super.init(frame: host.bounds)
    autoresizingMask = [.flexibleWidth, .flexibleHeight]
    backgroundColor = .clear
    isOpaque = false
    accessibilityViewIsModal = true
    addAction(UIAction { [weak self] _ in self?.dismiss() }, for: .touchUpInside)
    host.addSubview(self)
    card.layer.cornerRadius = 22
    card.layer.cornerCurve = .continuous
    addSubview(card)
    chrome.attachGlass(to: card, cornerRadius: 22, interactive: false, isDark: model.paper.isDark,
                       hairline: .separator, hairlineWidth: 0.5)
    card.addSubview(scroll)
    scroll.backgroundColor = .clear
    scroll.isOpaque = false
    scroll.showsVerticalScrollIndicator = false
    scroll.contentInsetAdjustmentBehavior = .never
    body.axis = .vertical
    scroll.addSubview(body)
    rebuild()
    card.alpha = 0
    if !UIAccessibility.isReduceMotionEnabled {
      card.transform = CGAffineTransform(translationX: -8, y: -18).scaledBy(x: 0.94, y: 0.94)
    }
    UIView.animate(withDuration: 0.32, delay: 0, usingSpringWithDamping: 0.86,
                   initialSpringVelocity: 0.35, options: .allowUserInteraction) {
      self.card.alpha = 1
      self.card.transform = .identity
    }
  }

  required init?(coder: NSCoder) { fatalError() }

  func dismiss() { removeFromSuperview() }

  func update(_ next: State) {
    guard next != model else { return }
    if next.paper != model.paper {
      chrome.updateGlass(for: card, isDark: next.paper.isDark, hairline: .separator, hairlineWidth: 0.5)
    }
    model = next
    rebuild()
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    guard let anchor else { return }
    let y = anchor.convert(anchor.bounds, to: self).maxY + 8
    let width = min(326, max(1, bounds.width - 24))
    let size = body.systemLayoutSizeFitting(CGSize(width: width - 22, height: 0),
      withHorizontalFittingPriority: .required, verticalFittingPriority: .fittingSizeLevel)
    let height = max(1, min(ceil(size.height) + 22, bounds.height - 90, bounds.height - y - 8))
    card.frame = CGRect(x: 12, y: y, width: width, height: height)
    scroll.frame = card.bounds.insetBy(dx: 11, dy: 11)
    body.frame = CGRect(origin: .zero, size: size)
    scroll.contentSize = size
  }

  private func navigate(_ target: Page) {
    if page == .home { homeOffset = scroll.contentOffset.y }
    let transition = CATransition()
    transition.type = UIAccessibility.isReduceMotionEnabled ? .fade : .push
    transition.subtype = target == .home ? .fromLeft : .fromRight
    transition.duration = 0.22
    scroll.layer.add(transition, forKey: "page")
    page = target
    rebuild()
    scroll.contentOffset.y = target == .home ? homeOffset : 0
  }

  private func rebuild() {
    body.arrangedSubviews.forEach { $0.removeFromSuperview() }
    body.spacing = page == .home ? 5 : 8
    switch page {
    case .home: home()
    case .export: exports()
    case .demos: demos()
    }
    setNeedsLayout()
    layoutIfNeeded()
  }

  private func row(_ views: [UIView], equal: Bool = false, spacing: CGFloat = 5) -> UIStackView {
    let stack = UIStackView(arrangedSubviews: views)
    stack.spacing = spacing
    stack.alignment = .center
    if equal { stack.distribution = .fillEqually }
    return stack
  }

  private func label(_ title: String, small: Bool = false) -> UILabel {
    let v = UILabel()
    v.font = .systemFont(ofSize: small ? 12 : 14, weight: small ? .medium : .semibold)
    v.textColor = small ? .secondaryLabel : .label
    v.text = title
    v.numberOfLines = 1
    v.adjustsFontSizeToFitWidth = true
    v.minimumScaleFactor = 0.86
    return v
  }

  private func button(_ title: String, _ icon: String? = nil, height: CGFloat = 30,
                      active: Bool = false, tile: Bool = false, danger: Bool = false,
                      tap: @escaping (SMBrandPopoverView) -> Void) -> UIButton {
    var cfg = UIButton.Configuration.plain()
    cfg.title = title
    cfg.image = icon.flatMap { UIImage(systemName: $0, withConfiguration: UIImage.SymbolConfiguration(pointSize: tile ? 16 : 14, weight: .medium)) }
    cfg.imagePlacement = tile ? .top : .leading
    cfg.imagePadding = tile ? 2 : 6
    cfg.contentInsets = .init(top: 0, leading: 3, bottom: 0, trailing: 3)
    cfg.baseForegroundColor = danger ? .systemRed : active ? blue : .label
    if !tile && !danger {
      cfg.imageColorTransformer = UIConfigurationColorTransformer { [blue] _ in blue }
    }
    cfg.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
      var a = $0
      a.font = .systemFont(ofSize: tile || height <= 30 ? 12 : 14, weight: .medium)
      return a
    }
    let b = UIButton(configuration: cfg, primaryAction: nil)
    b.heightAnchor.constraint(equalToConstant: height).isActive = true
    b.layer.cornerRadius = tile ? 12 : height / 2
    b.backgroundColor = active ? blue.withAlphaComponent(0.14) : tile ? .quaternarySystemFill : .clear
    if tile && active { b.accessibilityTraits.insert(.selected) }
    b.addAction(UIAction { [weak self] _ in if let self { tap(self) } }, for: .touchUpInside)
    return b
  }

  private func outlined(_ title: String, _ icon: String, compact: Bool = false,
                        tap: @escaping (SMBrandPopoverView) -> Void) -> UIButton {
    let b = button(title, icon, height: compact ? 28 : 36, tap: tap)
    b.configuration?.cornerStyle = .fixed
    b.configuration?.background.cornerRadius = compact ? 14 : 11
    b.configuration?.background.backgroundColor = model.paper.isDark ? .tertiarySystemBackground : .white
    b.configuration?.background.strokeColor = .separator
    b.configuration?.background.strokeWidth = 0.5
    b.configuration?.titleLineBreakMode = .byTruncatingTail
    if compact {
      b.configuration?.baseForegroundColor = blue
      b.widthAnchor.constraint(equalToConstant: 94).isActive = true
    }
    return b
  }

  private func directorButton(_ title: String, danger: Bool = false, action: Action) -> UIButton {
    let b = button(title, height: 28, danger: danger) { $0.performAction(action) }
    b.widthAnchor.constraint(equalToConstant: 60).isActive = true
    b.backgroundColor = danger ? UIColor.systemRed.withAlphaComponent(0.11) : .tertiarySystemFill
    return b
  }

  private func toggle(_ title: String, on: Bool, action: Action) -> UISwitch {
    let control = UISwitch()
    control.isOn = on
    control.onTintColor = blue
    control.accessibilityLabel = title
    control.transform = CGAffineTransform(scaleX: 0.86, y: 0.86)
    control.addAction(UIAction { [weak self] _ in self?.performAction(action) }, for: .valueChanged)
    return control
  }

  private func finish(_ action: Action) {
    dismiss()
    performAction(action)
  }

  private func segments(_ titles: [String], _ index: Int, _ change: @escaping (SMBrandPopoverView, Int) -> Void) -> UISegmentedControl {
    let v = UISegmentedControl(items: titles)
    v.selectedSegmentIndex = index
    v.setTitleTextAttributes([.font: UIFont.systemFont(ofSize: 12, weight: .medium)], for: .normal)
    v.setTitleTextAttributes([.foregroundColor: blue], for: .selected)
    v.addAction(UIAction { [weak self, weak v] _ in
      if let self, let v { change(self, v.selectedSegmentIndex) }
    }, for: .valueChanged)
    return v
  }

  private func group(_ rows: [UIView], horizontal: Bool = false) -> UIStackView {
    let group = UIStackView(arrangedSubviews: rows)
    group.axis = horizontal ? .horizontal : .vertical
    group.spacing = horizontal ? 0 : 2
    group.isLayoutMarginsRelativeArrangement = true
    group.layoutMargins = horizontal ? .init(top: 2, left: 4, bottom: 2, right: 4)
      : .init(top: 4, left: 10, bottom: 4, right: 10)
    group.backgroundColor = .quaternarySystemFill
    group.layer.cornerRadius = horizontal ? 17 : 14
    return group
  }

  @discardableResult
  private func entry(_ title: String, _ icon: String, detail: String = "", danger: Bool = false,
                     tap: @escaping (SMBrandPopoverView) -> Void) -> UIButton {
    let b = button(title, icon, height: page == .home ? 34 : 36, danger: danger, tap: tap)
    b.contentHorizontalAlignment = .leading
    if !danger {
      let tail = label(detail + "  ›", small: true)
      tail.font = .systemFont(ofSize: 14, weight: .medium)
      tail.translatesAutoresizingMaskIntoConstraints = false
      b.addSubview(tail)
      tail.centerYAnchor.constraint(equalTo: b.centerYAnchor).isActive = true
      tail.trailingAnchor.constraint(equalTo: b.trailingAnchor, constant: -8).isActive = true
    }
    body.addArrangedSubview(b)
    return b
  }

  private func home() {
    let keys = ["2d", "3d", "geometry", "dyn"]
    body.addArrangedSubview(segments(["2D 画板", "3D 立体", "动点预设", "多式扫描"], keys.firstIndex(of: model.workspace) ?? 0) {
      $0.finish(.workspace(keys[$1]))
    })
    let tiles: [(String, String, Bool, Action)] = [
      ("网格", "grid", model.grid, .grid), ("吸附", "scope", model.snap, .snap),
      ("坐标轴", "chart.xyaxis.line", model.axes, .axes),
      (model.degrees ? "角度 DEG" : "弧度 RAD", "angle", model.degrees, .angle),
      ("精确符号", "function", model.exact, .exact), ("导数双视口", "rectangle.split.2x1", model.dual, .dual)
    ]
    for start in [0, 3] {
      body.addArrangedSubview(row(tiles[start..<start+3].map { title, icon, on, action in
        button(title, icon, height: 46, active: on, tile: true) { $0.performAction(action) }
      }, equal: true))
    }
    let viewport = group([
      button("−") { $0.performAction(.zoomOut) }, button("+") { $0.performAction(.zoomIn) },
      button("原点") { $0.performAction(.origin) }, button("适配") { $0.performAction(.fit) }
    ], horizontal: true)
    viewport.distribution = .fillEqually
    let dots = MathPaperTheme.allCases.map { theme in
      let b = button("") { $0.performAction(.paper(theme)) }
      b.accessibilityLabel = theme.title
      b.widthAnchor.constraint(equalToConstant: 25).isActive = true
      let dot = UIView(frame: CGRect(x: 3.5, y: 6, width: 18, height: 18))
      dot.isUserInteractionEnabled = false
      dot.backgroundColor = theme.bgColor
      dot.layer.cornerRadius = 9
      let selected = theme == model.paper
      let lightOutline = model.paper.isDark
        ? UIColor.white.withAlphaComponent(0.28)
        : UIColor(red: 15.0/255, green: 23.0/255, blue: 42.0/255, alpha: 0.16)
      let outline = theme.isDark ? UIColor.separator : lightOutline
      dot.layer.borderColor = (selected ? blue : outline).resolvedColor(with: traitCollection).cgColor
      dot.layer.borderWidth = selected ? 2 : (theme.isDark ? 0.5 : 1)
      if selected { b.accessibilityTraits.insert(.selected) }
      b.addSubview(dot)
      return b
    }
    body.addArrangedSubview(row([viewport, group(dots, horizontal: true)]))
    body.addArrangedSubview(sketchCard())
    body.addArrangedSubview(directorCard())
    body.addArrangedSubview(row([
      outlined("保存", "arrow.down") { $0.finish(.save) },
      outlined("打开", "folder") { $0.finish(.open) },
      outlined("导出…", "arrow.up") { $0.navigate(.export) }
    ], equal: true))
    let count = MathCatalog.calculusDemos.count + MathCatalog.geometryDemos.count
    entry("示例模板库（微积分 · 几何）", "square.grid.2x2", detail: "\(count) 个") { $0.navigate(.demos) }
    entry("代数 · 图层与分镜设置", "square.3.layers.3d") { $0.finish(.layers) }
    entry("应用设置", "gearshape") { $0.finish(.settings) }
    let line = UIView()
    line.backgroundColor = .separator
    line.heightAnchor.constraint(equalToConstant: 0.5).isActive = true
    body.addArrangedSubview(line)
    entry("清空画板", "trash", danger: true) { $0.finish(.clear) }
  }

  private func sketchCard() -> UIStackView {
    let layer = segments(["正式层", "草图层"], model.sketch ? 1 : 0) { panel, index in
      if (index == 1) != panel.model.sketch { panel.performAction(.sketch) }
    }
    layer.accessibilityLabel = "绘制图层"
    layer.widthAnchor.constraint(equalToConstant: 132).isActive = true

    let modes = ["visible", "ghost", "hidden"]
    let visibility = segments(["显示", "淡化", "隐藏"], modes.firstIndex(of: model.visibility) ?? 0) {
      $0.performAction(.visibility(modes[$1]))
    }
    let arcs = segments(["短交弧", "完整圆", "关闭"], model.compassMode) {
      $0.performAction(.compass($1))
    }
    func setting(_ title: String, _ selector: UISegmentedControl) -> UIStackView {
      selector.accessibilityLabel = title
      selector.widthAnchor.constraint(equalToConstant: 190).isActive = true
      return row([label(title, small: true), selector])
    }
    let marks = "自动几何记号（直角 / 等长 / 平行）"
    return group([
      row([label("草图与作图辅助"), layer]),
      setting("草图可见", visibility),
      setting("尺规作图弧", arcs),
      row([label(marks, small: true), toggle(marks, on: model.autoMark, action: .marks)])
    ])
  }

  private func directorCard() -> UIStackView {
    let only = "仅本镜可见"
    let controls = row([label(only, small: true), toggle(only, on: model.onlyBeat, action: .onlyBeat), UIView()])
    if model.hasBeats {
      controls.addArrangedSubview(directorButton(model.directing ? "暂停" : "恢复", action: .director))
      controls.addArrangedSubview(directorButton("清除", danger: true, action: .clearDirector))
    }
    return group([
      row([label("分步推演（导演）"), outlined("自动拆分", "scissors", compact: true) {
        $0.performAction(.split)
      }]),
      controls
    ])
  }

  private func header(_ title: String) {
    body.addArrangedSubview(row([button("返回", "chevron.left") { $0.navigate(.home) }, label(title), UIView()]))
  }

  private func exports() {
    header("导出与讲义")
    entry("导出动画 · MP4", "film") { $0.finish(.movie) }
    entry("导出工程、PNG 和 PDF", "doc.richtext") { $0.finish(.export(nil)) }
    entry("导出 LaTeX / TikZ", "function") { $0.finish(.tikz) }
    entry("分镜讲义 · SVG 和 PDF", "rectangle.stack") { $0.finish(.handouts) }
    if model.canInsert || model.canRead || model.canUndoCard { body.addArrangedSubview(label("笔记卡片", small: true)) }
    if model.canInsert {
      entry("插入笔记卡片", "plus.rectangle") { $0.finish(.export(false)) }
      entry("更新原卡片", "arrow.clockwise") { $0.finish(.export(true)) }
    }
    if model.canRead { entry("读取卡片", "doc") { $0.finish(.readCard) } }
    if model.canUndoCard { entry("撤销卡片操作", "arrow.uturn.backward") { $0.finish(.undoCard) } }
  }

  private func demos() {
    header("示例模板库")
    body.addArrangedSubview(segments(["函数与微积分", "几何与轨迹"], geometry ? 1 : 0) {
      $0.geometry = $1 == 1
      $0.rebuild()
    })
    for demo in geometry ? MathCatalog.geometryDemos : MathCatalog.calculusDemos {
      let b = button(demo.title, height: 48) { $0.finish(.demo(demo)) }
      b.configuration?.subtitle = demo.tag
      b.configuration?.subtitleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
        var a = $0
        a.font = .systemFont(ofSize: 12)
        a.foregroundColor = .secondaryLabel
        return a
      }
      b.contentHorizontalAlignment = .leading
      body.addArrangedSubview(b)
    }
  }
}
