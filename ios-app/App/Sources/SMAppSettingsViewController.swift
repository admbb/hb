import UIKit

extension Notification.Name {
  static let smAppIconDidChange = Notification.Name("sm.ui.appIconDidChange")
  static let smStatusBarPreferenceDidChange = Notification.Name("sm.ui.statusBarPreferenceDidChange")
}

/// Shared display preferences for SampiMath.
enum SMDisplayPreferences {
  static let precisionKey = "sm.board.decimals"
  static let twoTap = "sm.board.twoFingerTap"
  static let threeTap = "sm.board.threeFingerTap"
  static let actions = ["关闭", "移动", "显隐界面", "撤销", "重做"]
  static func shortcut(_ key: String, _ defaults: UserDefaults = .standard) -> Int {
    if let action = defaults.object(forKey: key) as? Int, actions.indices.contains(action) { return action }
    return key == twoTap ? 2 : 1
  }
  static let pencilKey = "sm.board.pencil"
  static let hapticKey = "sm.board.haptic"
  static var pencil: Int { UserDefaults.standard.integer(forKey: pencilKey) }
  static func number(_ value: Double) -> String {
    let digits = UserDefaults.standard.integer(forKey: precisionKey)
    return String(format: "%.*f", (1...3).contains(digits) ? digits : 2, value)
  }
  static func haptics(_ defaults: UserDefaults = .standard) -> Bool {
    defaults.object(forKey: hapticKey) as? Bool ?? true
  }

  static let hideStatusBarKey = "sm.ui.hideStatusBar"

  static func isStatusBarHidden(defaults: UserDefaults = .standard) -> Bool {
    defaults.bool(forKey: hideStatusBarKey)
  }

  static func setStatusBarHidden(_ hidden: Bool, defaults: UserDefaults = .standard) {
    defaults.set(hidden, forKey: hideStatusBarKey)
    NotificationCenter.default.post(name: .smStatusBarPreferenceDidChange, object: nil)
  }
}

/// Three confirmed SampiMath icon themes matching Info.plist & Assets.xcassets.
enum SMAppIconOption: String, CaseIterable {
  case obsidian
  case archival = "AppIconArchival"
  case gold = "AppIconGold"

  var alternateIconName: String? { self == .obsidian ? nil : rawValue }

  var displayName: String {
    switch self {
    case .obsidian: return "黑曜靛蓝"
    case .archival: return "浅色档案纸"
    case .gold: return "黑金典藏"
    }
  }

  @MainActor func preview(in bundle: Bundle = .main) -> UIImage? {
    let prefix = alternateIconName ?? "AppIconPrimary"
    return UIImage(named: prefix + "Preview", in: bundle, compatibleWith: nil)
  }
}

/// Side-by-side native App Icon selector mirroring SampiFolio's `SFAppIconGrid`.
@MainActor
final class SMAppIconGrid: UIStackView {
  var onSelect: ((SMAppIconOption) -> Void)?
  private let hint = UILabel()
  private let options = UIStackView()
  private var slots: [(option: SMAppIconOption, button: UIButton, tile: UIImageView, badge: UIImageView)] = []

  override init(frame: CGRect) {
    super.init(frame: frame)
    accessibilityIdentifier = "settings.appIcons"
    axis = .vertical
    spacing = 10

    options.axis = .horizontal
    options.distribution = .fillEqually
    options.spacing = 12
    addArrangedSubview(options)

    hint.numberOfLines = 0
    hint.font = .systemFont(ofSize: 12)
    hint.textColor = .secondaryLabel
    hint.textAlignment = .center
    addArrangedSubview(hint)

    for option in SMAppIconOption.allCases {
      let button = SFDesignTokens.button(type: .custom)
      button.accessibilityIdentifier = "settings.icon.\(option.rawValue)"
      let tile = UIImageView(image: option.preview())
      tile.layer.cornerCurve = .continuous
      tile.layer.cornerRadius = 13
      tile.clipsToBounds = true
      tile.backgroundColor = .tertiarySystemFill
      tile.contentMode = .scaleAspectFill

      let badge = UIImageView(image: UIImage(systemName: "checkmark.circle.fill"))
      badge.backgroundColor = .systemBackground
      badge.tintColor = SFDesignTokens.brandAccent
      badge.layer.cornerRadius = 10
      badge.clipsToBounds = true

      let caption = UILabel()
      caption.text = option.displayName
      caption.font = .systemFont(ofSize: 12, weight: .medium)
      caption.textColor = .label
      caption.numberOfLines = 0
      caption.textAlignment = .center

      for child in [tile, badge, caption] as [UIView] {
        child.translatesAutoresizingMaskIntoConstraints = false
        button.addSubview(child)
      }
      NSLayoutConstraint.activate([
        tile.widthAnchor.constraint(equalToConstant: 56),
        tile.heightAnchor.constraint(equalToConstant: 56),
        tile.centerXAnchor.constraint(equalTo: button.centerXAnchor),
        tile.topAnchor.constraint(equalTo: button.topAnchor, constant: 4),
        badge.widthAnchor.constraint(equalToConstant: 20),
        badge.heightAnchor.constraint(equalToConstant: 20),
        badge.trailingAnchor.constraint(equalTo: tile.trailingAnchor, constant: 4),
        badge.bottomAnchor.constraint(equalTo: tile.bottomAnchor, constant: 4),
        caption.topAnchor.constraint(equalTo: tile.bottomAnchor, constant: 7),
        caption.leadingAnchor.constraint(equalTo: button.leadingAnchor),
        caption.trailingAnchor.constraint(equalTo: button.trailingAnchor),
        caption.bottomAnchor.constraint(equalTo: button.bottomAnchor, constant: -4),
      ])
      button.accessibilityLabel = option.displayName
      button.addAction(UIAction { [weak self] _ in
        guard UIApplication.shared.alternateIconName != option.alternateIconName else { return }
        self?.onSelect?(option)
      }, for: .touchUpInside)
      options.addArrangedSubview(button)
      slots.append((option, button, tile, badge))
    }
    refresh()
  }

  @available(*, unavailable)
  required init(coder: NSCoder) { fatalError() }

  func refresh() {
    let app = UIApplication.shared
    let hasAlternates = slots.contains { $0.option != .obsidian && $0.tile.image != nil }
    hint.text = !hasAlternates ? "当前仅提供默认图标" : "当前设备不支持更换应用图标"
    hint.isHidden = hasAlternates && app.supportsAlternateIcons
    let borderColor = SFDesignTokens.brandAccent.resolvedColor(with: traitCollection).cgColor
    for (option, button, tile, badge) in slots {
      let available = option == .obsidian || tile.image != nil
      let selected = available && app.alternateIconName == option.alternateIconName
      button.isEnabled = selected || (available && app.supportsAlternateIcons)
      button.isAccessibilityElement = available
      if selected { button.accessibilityTraits.insert(.selected) }
      else { button.accessibilityTraits.remove(.selected) }
      button.accessibilityValue = selected ? "当前图标" : nil
      badge.isHidden = !selected
      badge.tintColor = SFDesignTokens.brandAccent.resolvedColor(with: traitCollection)
      badge.backgroundColor = .secondarySystemGroupedBackground
      tile.layer.borderWidth = selected ? 2 : 0
      tile.layer.borderColor = borderColor
    }
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    let desired: NSLayoutConstraint.Axis = bounds.width > 0 && bounds.width < 250 ? .vertical : .horizontal
    if options.axis != desired { options.axis = desired }
  }

  override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
    super.traitCollectionDidChange(previousTraitCollection)
    refresh()
  }
}

/// Native iPad App Settings sheet following SampiFolio & Sampi-UI-Design-System.
/// Houses Display (status bar toggle), App Icons (3 native themes), and Launch Animation controls.
@MainActor
final class SMAppSettingsViewController: UIViewController {
  var onPrecisionChange: (() -> Void)?
  private let defaults: UserDefaults
  private weak var hostWindow: UIWindow?

  private let scroll = UIScrollView()
  private let content = UIStackView()
  private let iconGrid = SMAppIconGrid(frame: .zero)
  private var launchThemeButtons: [(SMLaunchAnimationTheme, UIButton)] = []
  private weak var launchThemeStack: UIStackView?
  private weak var launchGuidesSwitch: UISwitch?
  private weak var launchSoundSwitch: UISwitch?
  private weak var launchPreviewBtn: UIButton?
  private var hairlineViews: [UIView] = []

  init(hostWindow: UIWindow?, defaults: UserDefaults = .standard) {
    self.hostWindow = hostWindow
    self.defaults = defaults
    super.init(nibName: nil, bundle: nil)
    modalPresentationStyle = .formSheet
    preferredContentSize = CGSize(width: 480, height: 650)
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) { fatalError() }

  private var hairlineWidth: CGFloat {
    1.0 / max(traitCollection.displayScale, 1.0)
  }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemGroupedBackground
    buildChrome()
    buildSections()
  }

  override func viewWillAppear(_ animated: Bool) {
    super.viewWillAppear(animated)
    iconGrid.refresh()
    refreshLaunchControls()
  }

  private func buildChrome() {
    let header = UIView()
    header.translatesAutoresizingMaskIntoConstraints = false
    header.backgroundColor = .systemGroupedBackground

    let titleLabel = UILabel()
    titleLabel.text = "设置"
    titleLabel.font = .systemFont(ofSize: 20, weight: .semibold)
    titleLabel.textColor = .label
    titleLabel.translatesAutoresizingMaskIntoConstraints = false

    let closeBtn = SFDesignTokens.button(type: .close)
    closeBtn.accessibilityLabel = "关闭设置"
    closeBtn.translatesAutoresizingMaskIntoConstraints = false
    closeBtn.addAction(UIAction { [weak self] _ in
      self?.dismiss(animated: true)
    }, for: .touchUpInside)

    let sep = makeHairline()
    sep.translatesAutoresizingMaskIntoConstraints = false

    header.addSubview(titleLabel)
    header.addSubview(closeBtn)
    header.addSubview(sep)
    view.addSubview(header)

    scroll.translatesAutoresizingMaskIntoConstraints = false
    scroll.alwaysBounceVertical = true
    view.addSubview(scroll)

    content.axis = .vertical
    content.spacing = 12
    content.translatesAutoresizingMaskIntoConstraints = false
    scroll.addSubview(content)

    NSLayoutConstraint.activate([
      header.topAnchor.constraint(equalTo: view.topAnchor),
      header.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      header.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      header.heightAnchor.constraint(equalToConstant: 58),
      titleLabel.leadingAnchor.constraint(equalTo: header.leadingAnchor, constant: 20),
      titleLabel.centerYAnchor.constraint(equalTo: header.centerYAnchor),
      closeBtn.trailingAnchor.constraint(equalTo: header.trailingAnchor, constant: -16),
      closeBtn.centerYAnchor.constraint(equalTo: header.centerYAnchor),
      sep.leadingAnchor.constraint(equalTo: header.leadingAnchor),
      sep.trailingAnchor.constraint(equalTo: header.trailingAnchor),
      sep.bottomAnchor.constraint(equalTo: header.bottomAnchor),

      scroll.topAnchor.constraint(equalTo: header.bottomAnchor),
      scroll.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      scroll.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      scroll.bottomAnchor.constraint(equalTo: view.bottomAnchor),

      content.topAnchor.constraint(equalTo: scroll.contentLayoutGuide.topAnchor, constant: 16),
      content.bottomAnchor.constraint(equalTo: scroll.contentLayoutGuide.bottomAnchor, constant: -24),
      content.leadingAnchor.constraint(equalTo: scroll.frameLayoutGuide.leadingAnchor, constant: 18),
      content.trailingAnchor.constraint(equalTo: scroll.frameLayoutGuide.trailingAnchor, constant: -18),
    ])
  }

  private func buildSections() {
    // 1. Display & Status Bar
    content.addArrangedSubview(makeSectionHeader("界面与显示"))
    let statusRow = makeToggleRow(
      "隐藏顶部状态栏",
      subtitle: "隐藏时间、电量与 Wi-Fi",
      id: "settings.display.hideStatusBar",
      isOn: SMDisplayPreferences.isStatusBarHidden(defaults: defaults)
    ) { [weak self] on in
      guard let self else { return }
      SMDisplayPreferences.setStatusBarHidden(on, defaults: self.defaults)
      self.setNeedsStatusBarAppearanceUpdate()
    }
    content.addArrangedSubview(makeCard([statusRow.row]))

    typealias BoardPrefs = SMDisplayPreferences
    content.addArrangedSubview(makeSectionHeader("画板与交互"))
    func choice(_ title: String, _ options: [String], key: String, offset: Int = 0) -> UIView {
      let caption = UILabel()
      caption.text = title
      caption.font = .systemFont(ofSize: 15, weight: .medium)
      let picker = UISegmentedControl(items: options)
      picker.accessibilityIdentifier = key
      let index = [BoardPrefs.twoTap, BoardPrefs.threeTap].contains(key)
        ? BoardPrefs.shortcut(key, defaults) : defaults.integer(forKey: key) - offset
      picker.selectedSegmentIndex = options.indices.contains(index) ? index : 1
      picker.addAction(UIAction { [weak self, weak picker] _ in
        guard let self, let picker else { return }
        self.defaults.set(picker.selectedSegmentIndex + offset, forKey: key)
        if key == BoardPrefs.precisionKey { self.onPrecisionChange?() }
      }, for: .valueChanged)
      let stack = UIStackView(arrangedSubviews: [caption, picker])
      stack.axis = .vertical
      stack.spacing = 8
      return padded(stack, insets: .init(top: 12, left: 16, bottom: 12, right: 16))
    }
    let feedback = makeToggleRow("触觉反馈", subtitle: "吸附、对齐与滑动刻度", id: BoardPrefs.hapticKey,
      isOn: BoardPrefs.haptics(defaults)) { [weak self] on in
      self?.defaults.set(on, forKey: BoardPrefs.hapticKey)
    }
    content.addArrangedSubview(makeCard([
      choice("数值小数精度", ["1 位", "2 位", "3 位"], key: BoardPrefs.precisionKey, offset: 1),
      choice("Apple Pencil 双击", ["切草图", "撤销", "清屏"], key: BoardPrefs.pencilKey),
      feedback.row
    ]))
    content.addArrangedSubview(makeSectionHeader("多指快捷手势"))
    content.addArrangedSubview(makeCard([
      choice("双指轻点", BoardPrefs.actions, key: BoardPrefs.twoTap),
      choice("三指轻点", BoardPrefs.actions, key: BoardPrefs.threeTap)
    ]))
    content.addArrangedSubview(makeSectionHeader("外接键盘快捷键"))
    let keys = UILabel()
    keys.numberOfLines = 0
    keys.font = .systemFont(ofSize: 14)
    keys.text = "H  清屏或恢复　 X  切换草图　 =  算式\n⌘Z  撤销　 ⇧⌘Z  重做　 ⇧回车  下一镜\n⌘S  保存　 ⌘O  打开　 Esc  退出输入\n演播时　← / →  切镜　 R  重播"
    content.addArrangedSubview(makeCard([padded(keys, insets: .init(top: 14, left: 16, bottom: 14, right: 16))]))

    // 2. App Icons
    content.addArrangedSubview(makeSectionHeader("应用图标"))
    iconGrid.onSelect = { [weak self] option in
      self?.selectIcon(option)
    }
    content.addArrangedSubview(makeCard([padded(iconGrid, insets: UIEdgeInsets(top: 14, left: 12, bottom: 12, right: 12))]))

    // 3. Launch Animation
    typealias Prefs = SMLaunchAnimationPreferences
    content.addArrangedSubview(makeSectionHeader("启动动画"))

    let enabledRow = makeToggleRow(
      "启动动画",
      subtitle: nil,
      id: "settings.launch.enabled",
      isOn: Prefs.isEnabled(defaults: defaults)
    ) { [weak self] on in
      guard let self else { return }
      Prefs.setEnabled(on, defaults: self.defaults)
      self.refreshLaunchControls()
    }
    content.addArrangedSubview(makeCard([enabledRow.row]))

    let themeStack = UIStackView()
    themeStack.axis = .vertical
    themeStack.spacing = 4
    themeStack.accessibilityIdentifier = "settings.launch.theme"
    launchThemeStack = themeStack
    launchThemeButtons.removeAll()
    for theme in SMLaunchAnimationTheme.allCases {
      let btn = SFDesignTokens.button(configuration: .plain())
      btn.accessibilityIdentifier = "settings.launch.theme.\(theme.rawValue)"
      btn.contentHorizontalAlignment = .leading
      btn.heightAnchor.constraint(greaterThanOrEqualToConstant: 44).isActive = true
      btn.addAction(UIAction { [weak self] _ in
        guard let self else { return }
        Prefs.setTheme(theme, defaults: self.defaults)
        self.refreshLaunchControls()
      }, for: .touchUpInside)
      launchThemeButtons.append((theme, btn))
      themeStack.addArrangedSubview(btn)
    }

    let guidesRow = makeToggleRow(
      "几何辅助线",
      subtitle: nil,
      id: "settings.launch.guides",
      isOn: Prefs.showGuides(defaults: defaults)
    ) { [defaults] on in
      Prefs.setShowGuides(on, defaults: defaults)
    }
    launchGuidesSwitch = guidesRow.toggle

    let soundRow = makeToggleRow(
      "启动音效",
      subtitle: nil,
      id: "settings.launch.sound",
      isOn: Prefs.soundEnabled(defaults: defaults)
    ) { [defaults] on in
      Prefs.setSoundEnabled(on, defaults: defaults)
    }
    launchSoundSwitch = soundRow.toggle

    let themeCaption = UILabel()
    themeCaption.text = "动画主题"
    themeCaption.font = .systemFont(ofSize: 13, weight: .medium)
    themeCaption.textColor = .secondaryLabel
    let themeGroup = UIStackView(arrangedSubviews: [themeCaption, themeStack])
    themeGroup.axis = .vertical
    themeGroup.spacing = 6

    content.addArrangedSubview(makeCard([
      padded(themeGroup, insets: UIEdgeInsets(top: 12, left: 16, bottom: 10, right: 16)),
      guidesRow.row,
      soundRow.row,
    ]))

    var pCfg = UIButton.Configuration.filled()
    pCfg.title = "预览启动动画"
    pCfg.image = UIImage(systemName: "play.circle")
    pCfg.imagePadding = 8
    pCfg.baseBackgroundColor = SFDesignTokens.primaryFill
    pCfg.baseForegroundColor = .white
    pCfg.cornerStyle = .medium
    pCfg.contentInsets = NSDirectionalEdgeInsets(top: 12, leading: 16, bottom: 12, trailing: 16)
    let previewBtn = SFDesignTokens.button(configuration: pCfg, primaryAction: UIAction { [weak self] _ in
      guard let self, let window = self.hostWindow ?? self.view.window else { return }
      SMLaunchSplashView.present(in: window, isPreview: true, defaults: self.defaults)
    })
    previewBtn.accessibilityIdentifier = "settings.launch.preview"
    previewBtn.heightAnchor.constraint(greaterThanOrEqualToConstant: 46).isActive = true
    launchPreviewBtn = previewBtn
    content.addArrangedSubview(previewBtn)

    let footnote = UILabel()
    footnote.text = "若系统已开启「减弱动态效果」，启动时将自动切换为 250ms 柔和淡入淡出。回放不会影响当前画板、文档、选区或视口。"
    footnote.font = .systemFont(ofSize: 12)
    footnote.textColor = .secondaryLabel
    footnote.numberOfLines = 0
    content.addArrangedSubview(padded(footnote, insets: UIEdgeInsets(top: 0, left: 6, bottom: 0, right: 6)))

    refreshLaunchControls()
  }

  private func selectIcon(_ option: SMAppIconOption) {
    let app = UIApplication.shared
    guard app.supportsAlternateIcons,
          app.alternateIconName != option.alternateIconName,
          iconGrid.isUserInteractionEnabled else { return }
    iconGrid.isUserInteractionEnabled = false
    app.setAlternateIconName(option.alternateIconName) { [weak self] error in
      DispatchQueue.main.async {
        if error == nil { NotificationCenter.default.post(name: .smAppIconDidChange, object: nil) }
        guard let self else { return }
        self.iconGrid.isUserInteractionEnabled = true
        self.iconGrid.refresh()
        if let error {
          let alert = UIAlertController(
            title: "无法更换应用图标",
            message: error.localizedDescription,
            preferredStyle: .alert
          )
          alert.addAction(UIAlertAction(title: "好", style: .default))
          self.present(alert, animated: true)
        } else {
          UIAccessibility.post(notification: .announcement, argument: "已切换为\(option.displayName)图标")
        }
      }
    }
  }

  private func refreshLaunchControls() {
    let enabled = SMLaunchAnimationPreferences.isEnabled(defaults: defaults)
    let activeTheme = SMLaunchAnimationPreferences.theme(defaults: defaults)
    launchGuidesSwitch?.isEnabled = enabled
    launchGuidesSwitch?.alpha = enabled ? 1 : 0.5
    launchSoundSwitch?.isEnabled = enabled
    launchSoundSwitch?.alpha = enabled ? 1 : 0.5
    launchPreviewBtn?.isEnabled = enabled
    launchPreviewBtn?.alpha = enabled ? 1 : 0.5
    let accent = SFDesignTokens.brandAccent.resolvedColor(with: traitCollection)
    for (theme, button) in launchThemeButtons {
      let selected = (theme == activeTheme)
      var cfg = UIButton.Configuration.plain()
      cfg.title = theme.title
      cfg.baseForegroundColor = enabled ? .label : .secondaryLabel
      cfg.image = UIImage(systemName: selected ? "checkmark.circle.fill" : "circle")
      cfg.imagePadding = 10
      cfg.imageColorTransformer = UIConfigurationColorTransformer { _ in
        selected ? accent : .secondaryLabel
      }
      cfg.background.cornerRadius = 10
      cfg.background.backgroundColor = selected ? accent.withAlphaComponent(0.14) : .clear
      cfg.contentInsets = NSDirectionalEdgeInsets(top: 8, leading: 12, bottom: 8, trailing: 12)
      button.configuration = cfg
      button.isEnabled = enabled
      button.alpha = enabled ? 1 : 0.55
      button.accessibilityTraits = selected ? [.button, .selected] : [.button]
    }
  }

  // MARK: - Helpers
  private func makeSectionHeader(_ text: String) -> UILabel {
    let l = UILabel()
    l.text = text
    l.font = .systemFont(ofSize: 12.5, weight: .semibold)
    l.textColor = .secondaryLabel
    return l
  }

  private func makeToggleRow(
    _ title: String,
    subtitle: String?,
    id: String,
    isOn: Bool,
    onChange: @escaping (Bool) -> Void
  ) -> (row: UIView, toggle: UISwitch) {
    let row = UIStackView()
    row.axis = .horizontal
    row.alignment = .center
    row.spacing = 12
    row.isLayoutMarginsRelativeArrangement = true
    row.layoutMargins = UIEdgeInsets(top: 10, left: 16, bottom: 10, right: 16)

    let textStack = UIStackView()
    textStack.axis = .vertical
    textStack.spacing = 2
    let label = UILabel()
    label.text = title
    label.font = .systemFont(ofSize: 15, weight: .regular)
    label.textColor = .label
    textStack.addArrangedSubview(label)
    if let subtitle {
      let sub = UILabel()
      sub.text = subtitle
      sub.font = .systemFont(ofSize: 12)
      sub.textColor = .secondaryLabel
      textStack.addArrangedSubview(sub)
    }

    let sw = UISwitch()
    sw.isOn = isOn
    sw.onTintColor = SFDesignTokens.brandAccent
    sw.accessibilityIdentifier = id
    sw.addAction(UIAction { [weak sw] _ in
      guard let sw else { return }
      onChange(sw.isOn)
    }, for: .valueChanged)

    row.addArrangedSubview(textStack)
    row.addArrangedSubview(sw)
    row.heightAnchor.constraint(greaterThanOrEqualToConstant: 48).isActive = true
    return (row, sw)
  }

  private func makeCard(_ rows: [UIView]) -> UIView {
    let card = UIStackView()
    card.axis = .vertical
    card.backgroundColor = .secondarySystemGroupedBackground
    card.layer.cornerRadius = 14
    card.layer.cornerCurve = .continuous
    card.layer.borderWidth = hairlineWidth
    card.layer.borderColor = UIColor.separator.withAlphaComponent(0.35).cgColor
    card.clipsToBounds = true
    for (idx, row) in rows.enumerated() {
      card.addArrangedSubview(row)
      if idx + 1 < rows.count {
        let sepWrap = UIView()
        let sep = makeHairline()
        sep.translatesAutoresizingMaskIntoConstraints = false
        sepWrap.addSubview(sep)
        NSLayoutConstraint.activate([
          sep.leadingAnchor.constraint(equalTo: sepWrap.leadingAnchor, constant: 16),
          sep.trailingAnchor.constraint(equalTo: sepWrap.trailingAnchor),
          sep.topAnchor.constraint(equalTo: sepWrap.topAnchor),
          sep.bottomAnchor.constraint(equalTo: sepWrap.bottomAnchor),
        ])
        card.addArrangedSubview(sepWrap)
      }
    }
    return card
  }

  private func makeHairline() -> UIView {
    let v = UIView()
    v.backgroundColor = UIColor.separator.withAlphaComponent(0.45)
    v.heightAnchor.constraint(equalToConstant: hairlineWidth).isActive = true
    hairlineViews.append(v)
    return v
  }

  private func padded(_ child: UIView, insets: UIEdgeInsets) -> UIView {
    let wrap = UIView()
    child.translatesAutoresizingMaskIntoConstraints = false
    wrap.addSubview(child)
    NSLayoutConstraint.activate([
      child.topAnchor.constraint(equalTo: wrap.topAnchor, constant: insets.top),
      child.bottomAnchor.constraint(equalTo: wrap.bottomAnchor, constant: -insets.bottom),
      child.leadingAnchor.constraint(equalTo: wrap.leadingAnchor, constant: insets.left),
      child.trailingAnchor.constraint(equalTo: wrap.trailingAnchor, constant: -insets.right),
    ])
    return wrap
  }

  override var prefersStatusBarHidden: Bool {
    SMDisplayPreferences.isStatusBarHidden(defaults: defaults)
  }

  override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
    super.traitCollectionDidChange(previousTraitCollection)
    iconGrid.refresh()
    refreshLaunchControls()
  }
}
