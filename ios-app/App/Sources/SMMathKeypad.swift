import UIKit

/// Self-contained liquid-glass math keypad with micro-pill category switcher,
/// 6-column equal-height keycap grid, and 0.95× tactile press feedback.
@MainActor final class SMMathKeypadView: UIStackView {
  let keyStrip = UIStackView()
  let keypadBar = UIStackView()
  let foldKey = SFDesignTokens.button()
  let keys = UIStackView()

  var keyHeight: NSLayoutConstraint!
  var onKey: ((MathKeypadItem) -> Void)?
  var onToggleFold: (() -> Void)?

  private var selectedTabIndex = 0
  private let tabTitles = ["123", "f(x)", "ABC", "#&¬"]
  private var isDark = false
  private var inkColor: UIColor = SFDesignTokens.ink
  private var ink2Color: UIColor = .secondaryLabel
  private var ink3Color: UIColor = .tertiaryLabel
  private var cardBgColor: UIColor = .white
  private var hoverBgColor: UIColor = UIColor.black.withAlphaComponent(0.05)
  private var actionFillColor: UIColor = SFDesignTokens.ink
  private var onActionFillColor: UIColor = .white

  override init(frame: CGRect) {
    super.init(frame: frame)
    axis = .vertical
    spacing = 0
    setup()
  }

  required init(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

  private func setup() {
    keypadBar.axis = .horizontal
    keypadBar.distribution = .fillEqually
    keypadBar.spacing = 2
    keypadBar.isLayoutMarginsRelativeArrangement = true
    keypadBar.layoutMargins = UIEdgeInsets(top: 3, left: 3, bottom: 3, right: 3)
    keypadBar.layer.cornerRadius = 16
    keypadBar.layer.cornerCurve = .continuous
    keypadBar.heightAnchor.constraint(equalToConstant: 32).isActive = true

    for (idx, title) in tabTitles.enumerated() {
      let btn = SFDesignTokens.button(
        configuration: .plain(),
        primaryAction: UIAction { [weak self] _ in
          guard let self else { return }
          self.selectedTabIndex = idx
          self.styleTabs()
          self.rebuildKeys()
        })
      btn.setTitle(title, for: .normal)
      btn.layer.cornerRadius = 13
      btn.layer.cornerCurve = .continuous
      btn.accessibilityLabel = title
      keypadBar.addArrangedSubview(btn)
    }

    keyStrip.addArrangedSubview(keypadBar)
    keyStrip.addArrangedSubview(foldKey)
    keyStrip.spacing = 6
    keyStrip.alignment = .center
    keyStrip.isLayoutMarginsRelativeArrangement = true
    keyStrip.layoutMargins = UIEdgeInsets(top: 5, left: 8, bottom: 5, right: 8)
    keyStrip.heightAnchor.constraint(equalToConstant: 42).isActive = true
    keyStrip.backgroundColor = .clear

    foldKey.widthAnchor.constraint(equalToConstant: 56).isActive = true
    foldKey.heightAnchor.constraint(equalToConstant: 32).isActive = true
    foldKey.titleLabel?.font = .systemFont(ofSize: 11.5, weight: .medium)
    foldKey.addAction(
      UIAction { [weak self] _ in self?.onToggleFold?() },
      for: .touchUpInside)

    keys.axis = .vertical
    keys.distribution = .fillEqually
    keys.spacing = 5
    keys.backgroundColor = .clear
    keys.isLayoutMarginsRelativeArrangement = true
    keys.layoutMargins = UIEdgeInsets(top: 4, left: 8, bottom: 8, right: 8)
    keyHeight = keys.heightAnchor.constraint(equalToConstant: 214)
    keyHeight.priority = .defaultHigh
    keyHeight.isActive = true

    addArrangedSubview(keyStrip)
    addArrangedSubview(keys)
    styleTabs()
    rebuildKeys()
  }

  func applyTheme(
    isDark: Bool,
    ink: UIColor,
    ink2: UIColor,
    ink3: UIColor,
    cardBg: UIColor,
    hoverBg: UIColor,
    actionFill: UIColor,
    onActionFill: UIColor
  ) {
    self.isDark = isDark
    self.inkColor = ink
    self.ink2Color = ink2
    self.ink3Color = ink3
    self.cardBgColor = cardBg
    self.hoverBgColor = hoverBg
    self.actionFillColor = actionFill
    self.onActionFillColor = onActionFill
    keypadBar.backgroundColor = isDark
      ? UIColor.white.withAlphaComponent(0.08)
      : UIColor.black.withAlphaComponent(0.05)
    foldKey.setTitleColor(ink3, for: .normal)
    styleTabs()
    rebuildKeys()
  }

  private func styleTabs() {
    for (idx, view) in keypadBar.arrangedSubviews.enumerated() {
      guard let btn = view as? UIButton else { continue }
      let on = (idx == selectedTabIndex)
      var cfg = btn.configuration ?? UIButton.Configuration.plain()
      cfg.title = tabTitles[idx]
      cfg.contentInsets = .zero
      cfg.baseForegroundColor = on ? (isDark ? inkColor : SFDesignTokens.ink) : ink3Color
      cfg.background.backgroundColor = on ? (isDark ? cardBgColor : .white) : .clear
      cfg.background.cornerRadius = 13
      cfg.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
        var out = $0
        out.font = .systemFont(ofSize: 11.5, weight: on ? .semibold : .medium)
        return out
      }
      btn.configuration = cfg
      btn.backgroundColor = .clear
      btn.layer.shadowColor = SFDesignTokens.shadowColor.cgColor
      btn.layer.shadowOpacity = on ? (isDark ? 0.25 : 0.08) : 0
      btn.layer.shadowRadius = 4
      btn.layer.shadowOffset = CGSize(width: 0, height: 1)
    }
  }

  func rebuildKeys() {
    keys.arrangedSubviews.forEach { $0.removeFromSuperview() }
    let items = MathCatalog.keypadTabs[selectedTabIndex]
    var cursor = 0
    while cursor < items.count {
      let row = UIStackView()
      row.distribution = .fillProportionally
      row.spacing = 5
      var cols = 0
      var rowButtons: [(UIButton, Bool)] = []
      while cursor < items.count && cols < 6 {
        let item = items[cursor]
        let span = item.wide ? 2 : 1
        if cols + span > 6 { break }
        cursor += 1
        cols += span
        let b = SFDesignTokens.button()
        b.setTitle(item.label, for: .normal)
        b.accessibilityIdentifier = "key-" + item.label
        b.addAction(UIAction { [weak self] _ in self?.onKey?(item) }, for: .touchUpInside)
        switch item.role {
        case "primary":
          b.backgroundColor = actionFillColor
          b.setTitleColor(onActionFillColor, for: .normal)
          b.titleLabel?.font = .systemFont(ofSize: 15, weight: .semibold)
        case "op":
          b.backgroundColor = hoverBgColor
          b.setTitleColor(ink2Color, for: .normal)
          b.titleLabel?.font = .systemFont(ofSize: 14, weight: .medium)
        case "var":
          b.backgroundColor = cardBgColor
          b.setTitleColor(inkColor, for: .normal)
          b.titleLabel?.font = UIFont(name: "Georgia-Italic", size: 15.5) ?? .italicSystemFont(ofSize: 15.5)
        case "fn":
          b.backgroundColor = cardBgColor
          b.setTitleColor(ink2Color, for: .normal)
          b.titleLabel?.font = .systemFont(ofSize: item.wide ? 11.5 : 12.5, weight: .medium)
        default:
          b.backgroundColor = cardBgColor
          b.setTitleColor(inkColor, for: .normal)
          b.titleLabel?.font = .systemFont(ofSize: 15, weight: .medium)
        }
        b.layer.borderWidth = 0.5
        b.layer.borderColor = (isDark ? UIColor.white.withAlphaComponent(0.10) : UIColor.black.withAlphaComponent(0.06)).cgColor
        b.layer.cornerRadius = 10
        b.layer.cornerCurve = .continuous
        b.layer.shadowColor = SFDesignTokens.shadowColor.cgColor
        b.layer.shadowOpacity = isDark ? 0.25 : 0.06
        b.layer.shadowRadius = 2
        b.layer.shadowOffset = CGSize(width: 0, height: 1)
        b.addTarget(self, action: #selector(keyPressDown(_:)), for: [.touchDown, .touchDragEnter])
        b.addTarget(self, action: #selector(keyPressUp(_:)), for: [.touchUpInside, .touchUpOutside, .touchCancel, .touchDragExit])
        row.addArrangedSubview(b)
        rowButtons.append((b, item.wide))
      }
      if let first = rowButtons.first?.0 {
        for (btn, wide) in rowButtons.dropFirst() {
          btn.widthAnchor.constraint(equalTo: first.widthAnchor, multiplier: wide ? 2.0 : 1.0).isActive = true
        }
      }
      keys.addArrangedSubview(row)
    }
  }

  @objc private func keyPressDown(_ sender: UIButton) {
    let dur: TimeInterval = UIAccessibility.isReduceMotionEnabled ? 0 : 0.08
    UIView.animate(withDuration: dur, delay: 0, options: [.curveEaseOut, .allowUserInteraction]) {
      sender.transform = CGAffineTransform(scaleX: 0.95, y: 0.95)
    }
  }

  @objc private func keyPressUp(_ sender: UIButton) {
    let dur: TimeInterval = UIAccessibility.isReduceMotionEnabled ? 0 : 0.12
    UIView.animate(withDuration: dur, delay: 0, options: [.curveEaseOut, .allowUserInteraction]) {
      sender.transform = .identity
    }
  }
}
