import UIKit

/// Centralized Liquid Glass chrome backdrop manager and lightweight HUD toast
/// for SampiMath floating capsules and glass cards.
@MainActor final class SMBoardChrome {
  private var backdrops: [ObjectIdentifier: (UIVisualEffectView, UIView)] = [:]
  private var interactiveFlags: [ObjectIdentifier: Bool] = [:]
  private let toastPill = SampiGlassPillView()
  private let toastLabel = UILabel()
  private var toastTimer: Timer?

  func attachGlass(
    to host: UIView,
    cornerRadius: CGFloat,
    interactive: Bool,
    isDark: Bool,
    hairline: UIColor,
    hairlineWidth: CGFloat
  ) {
    let key = ObjectIdentifier(host)
    interactiveFlags[key] = interactive
    if backdrops[key] == nil {
      let fx = UIVisualEffectView(effect: SFDesignTokens.makeGlassEffect(interactive: interactive))
      fx.frame = host.bounds
      fx.autoresizingMask = [.flexibleWidth, .flexibleHeight]
      fx.clipsToBounds = true
      fx.isUserInteractionEnabled = false
      fx.layer.cornerRadius = cornerRadius
      fx.layer.cornerCurve = .continuous

      let tint = UIView(frame: host.bounds)
      tint.autoresizingMask = [.flexibleWidth, .flexibleHeight]
      tint.isUserInteractionEnabled = false
      tint.layer.cornerRadius = cornerRadius
      tint.layer.cornerCurve = .continuous
      tint.layer.shadowColor = SFDesignTokens.shadowColor.cgColor
      tint.layer.shadowOffset = CGSize(width: 0, height: 1)
      tint.layer.shadowOpacity = 0.045
      tint.layer.shadowRadius = 2

      host.insertSubview(tint, at: 0)
      host.insertSubview(fx, at: 0)
      backdrops[key] = (fx, tint)
    }
    updateGlass(for: host, isDark: isDark, hairline: hairline, hairlineWidth: hairlineWidth)
  }

  func updateGlass(for host: UIView, isDark: Bool, hairline: UIColor, hairlineWidth: CGFloat) {
    let key = ObjectIdentifier(host)
    guard let (fx, tint) = backdrops[key] else { return }
    let reduce = UIAccessibility.isReduceTransparencyEnabled
    let interactive = interactiveFlags[key] ?? true
    fx.layer.cornerRadius = host.layer.cornerRadius
    tint.layer.cornerRadius = host.layer.cornerRadius
    tint.layer.borderColor = UIColor.white.withAlphaComponent(isDark ? 0.18 : 0.86).cgColor
    tint.layer.borderWidth = hairlineWidth
    if reduce {
      fx.effect = nil
      fx.isHidden = true
      tint.backgroundColor = isDark
        ? UIColor(red: 0.137, green: 0.149, blue: 0.173, alpha: 1)
        : .white
    } else {
      let next = SFDesignTokens.makeGlassEffect(interactive: interactive)
      fx.effect = next
      fx.isHidden = (next == nil)
      let strong = host is SMSelectionStyleBar
      tint.backgroundColor = isDark
        ? UIColor(red: 0.137, green: 0.149, blue: 0.173, alpha: strong ? 0.68 : 0.18)
        : UIColor.white.withAlphaComponent(strong ? 0.72 : 0.25)
    }
    host.isOpaque = false
    host.backgroundColor = .clear
    host.layer.borderColor = hairline.cgColor
    host.layer.borderWidth = hairlineWidth
    host.layer.shadowColor = SFDesignTokens.shadowColor.cgColor
    host.layer.shadowOpacity = isDark ? 0.28 : 0.07
    host.layer.shadowRadius = 16
    host.layer.shadowOffset = CGSize(width: 0, height: 5)
  }

  func configurePill(
    _ stack: UIStackView,
    interactive: Bool,
    in hostView: UIView,
    isDark: Bool,
    hairline: UIColor,
    hairlineWidth: CGFloat
  ) {
    stack.isOpaque = false
    stack.backgroundColor = .clear
    stack.spacing = 2
    stack.isLayoutMarginsRelativeArrangement = true
    stack.layoutMargins = UIEdgeInsets(top: 4, left: 4, bottom: 4, right: 4)
    stack.layer.cornerRadius = 22
    stack.layer.cornerCurve = .continuous
    attachGlass(
      to: stack,
      cornerRadius: 22,
      interactive: interactive,
      isDark: isDark,
      hairline: hairline,
      hairlineWidth: hairlineWidth)
    hostView.addSubview(stack)
  }

  func styleHeaderPill(_ button: UIButton, circular: Bool = false) {
    button.backgroundColor = UIColor.secondarySystemFill
    button.tintColor = .label
    button.layer.cornerRadius = 14
    button.layer.cornerCurve = .continuous
    button.heightAnchor.constraint(equalToConstant: 28).isActive = true
    if circular {
      button.widthAnchor.constraint(equalToConstant: 28).isActive = true
    } else {
      var cfg = button.configuration ?? UIButton.Configuration.plain()
      cfg.contentInsets = NSDirectionalEdgeInsets(top: 0, leading: 10, bottom: 0, trailing: 10)
      cfg.baseForegroundColor = .label
      cfg.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
        var out = $0
        out.font = .systemFont(ofSize: 12, weight: .medium)
        return out
      }
      button.configuration = cfg
    }
    button.setContentHuggingPriority(.required, for: .horizontal)
    button.setContentCompressionResistancePriority(.required, for: .horizontal)
  }

  func installToast(in layer: UIView) {
    toastPill.isHidden = true
    toastPill.isUserInteractionEnabled = false
    toastPill.applyCornerRadius(18)
    toastPill.stack.layoutMargins = UIEdgeInsets(top: 0, left: 14, bottom: 0, right: 14)
    toastPill.stack.isLayoutMarginsRelativeArrangement = true
    toastPill.stack.alignment = .center
    toastLabel.font = .systemFont(ofSize: 13, weight: .semibold)
    toastPill.stack.addArrangedSubview(toastLabel)
    layer.addSubview(toastPill)
  }

  func showToast(
    _ message: String,
    in bounds: CGRect,
    topY: CGFloat,
    isDark: Bool,
    ink: UIColor,
    hairline: UIColor,
    hairlineWidth: CGFloat
  ) {
    toastTimer?.invalidate()
    toastPill.applyMaterial(
      solidColor: isDark ? UIColor(red: 0.137, green: 0.149, blue: 0.173, alpha: 1) : .white,
      borderColor: hairline,
      borderWidth: hairlineWidth,
      shadowOpacity: isDark ? 0.28 : 0.07,
      interactive: true)
    toastLabel.text = message
    toastLabel.textColor = ink
    let size = toastLabel.sizeThatFits(CGSize(width: 280, height: 36))
    let w = size.width + 28
    toastPill.frame = CGRect(x: (bounds.width - w) / 2, y: topY, width: w, height: 36)
    SFMotion.animatePresence(toastPill, show: true)
    toastTimer = Timer.scheduledTimer(withTimeInterval: 1.0, repeats: false) { [weak self] _ in
      guard let self else { return }
      SFMotion.animatePresence(self.toastPill, show: false)
    }
  }
}
