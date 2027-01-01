import UIKit

enum SFDesignTokens {
  // MARK: - Sampi Ecosystem sRGB Color Tokens (tokens.json v1.0.0)
  static let brandAccent = UIColor { traits in
    switch (traits.userInterfaceStyle, traits.accessibilityContrast) {
    case (.dark, .high): return UIColor(red: 0xAE/255.0, green: 0xD6/255.0, blue: 1.0, alpha: 1)
    case (.dark, _): return UIColor(red: 0x40/255.0, green: 0x9C/255.0, blue: 1.0, alpha: 1)
    case (_, .high): return UIColor(red: 0x00/255.0, green: 0x47/255.0, blue: 0x9E/255.0, alpha: 1)
    default: return UIColor(red: 0x1D/255.0, green: 0x4E/255.0, blue: 0xD8/255.0, alpha: 1)
    }
  }

  static let brandText = UIColor { traits in
    switch (traits.userInterfaceStyle, traits.accessibilityContrast) {
    case (.dark, .high): return UIColor(red: 0xAE/255.0, green: 0xD6/255.0, blue: 1.0, alpha: 1)
    case (.dark, _): return UIColor(red: 0x80/255.0, green: 0xBE/255.0, blue: 1.0, alpha: 1)
    case (_, .high): return UIColor(red: 0x00/255.0, green: 0x47/255.0, blue: 0x9E/255.0, alpha: 1)
    default: return UIColor(red: 0x00/255.0, green: 0x59/255.0, blue: 0xC7/255.0, alpha: 1)
    }
  }

  /// Safe solid primary fill that guarantees ≥ 4.5:1 contrast with white text in BOTH light and dark mode.
  static let primaryFill = UIColor(red: 0x1D/255.0, green: 0x4E/255.0, blue: 0xD8/255.0, alpha: 1)

  static let ink = UIColor(red: 0x1D/255.0, green: 0x27/255.0, blue: 0x3B/255.0, alpha: 1)

  static let actionFill = UIColor { traits in
    traits.userInterfaceStyle == .dark ? brandAccent.resolvedColor(with: traits) : ink
  }

  /// On dark #409CFF, white text is only 2.83:1 — must use deep ink #1D273B.
  static let onActionFill = UIColor { traits in
    traits.userInterfaceStyle == .dark ? ink : .white
  }

  static let iconHoverTint = UIColor { traits in
    switch (traits.userInterfaceStyle, traits.accessibilityContrast) {
    case (.dark, .high): return UIColor(red: 0xAE/255.0, green: 0xD6/255.0, blue: 1.0, alpha: 1)
    case (.dark, _): return UIColor(red: 0x40/255.0, green: 0x9C/255.0, blue: 1.0, alpha: 1)
    case (_, .high): return UIColor(red: 0x00/255.0, green: 0x47/255.0, blue: 0x9E/255.0, alpha: 1)
    default: return UIColor(red: 0x25/255.0, green: 0x63/255.0, blue: 0xEB/255.0, alpha: 1)
    }
  }

  static let shadowColor = UIColor(red: 0x0F/255.0, green: 0x17/255.0, blue: 0x29/255.0, alpha: 1)

  // MARK: - Unified Button Policy Factory (§6.1 + §4.2 + §6.3)
  @MainActor static func button(type: UIButton.ButtonType = .system) -> UIButton {
    let button = SFPolicyButton(type: type)
    applyNoPlatterHover(to: button)
    return button
  }

  @MainActor static func button(
    configuration: UIButton.Configuration, primaryAction: UIAction? = nil
  ) -> UIButton {
    let button = SFPolicyButton(configuration: configuration, primaryAction: primaryAction)
    applyNoPlatterHover(to: button)
    return button
  }

  @MainActor static func applyNoPlatterHover(to button: UIButton) {
    button.isPointerInteractionEnabled = true
    if #available(iOS 17.0, *) { button.hoverStyle = nil }
    if button.pointerStyleProvider == nil {
      button.pointerStyleProvider = { btn, _, _ in
        // No system platter bubble; clean minimal magnetic pointer effect.
        let preview = UITargetedPreview(view: btn)
        return UIPointerStyle(effect: .hover(preview, preferredTintMode: .none, prefersShadow: false, prefersScaledContent: false))
      }
    }
  }

  // MARK: - 3-Tier Single-Layer Glass Material (§3.1 / §3.2)
  /// Creates a single-layer blur/glass effect view respecting Reduce Transparency.
  /// Tier 1: iOS 26+ UIGlassEffect(.regular, isInteractive: interactive)
  /// Tier 2: UIBlurEffect(.systemUltraThinMaterialLight)
  /// Tier 3: Reduce Transparency -> nil effect (caller shows solid fallback color).
  static func makeGlassEffect(interactive: Bool = false) -> UIVisualEffect? {
    if UIAccessibility.isReduceTransparencyEnabled {
      return nil
    }
    #if compiler(>=6.2)
    if #available(iOS 26.0, *) {
      let glass = UIGlassEffect(style: .regular)
      glass.isInteractive = interactive
      return glass
    }
    #endif
    return UIBlurEffect(style: .systemMaterial)
  }
}

/// Button enforcing Sampi §4.2 (≥44×44pt expanded hit target for non-pencil),
/// §6.1 (1.08× icon hover + iconHoverTint, 0.92× press scale), and §6.2 Reduce Motion.
@MainActor
final class SFPolicyButton: UIButton {
  private var savedTint: UIColor?
  private var isPointerHovered = false
  private var hoverRecognizer: UIHoverGestureRecognizer?

  override init(frame: CGRect) {
    super.init(frame: frame)
    setupPolicy()
  }

  required init?(coder: NSCoder) {
    super.init(coder: coder)
    setupPolicy()
  }

  private func setupPolicy() {
    let hover = UIHoverGestureRecognizer(target: self, action: #selector(handleHover(_:)))
    addGestureRecognizer(hover)
    hoverRecognizer = hover
    addTarget(self, action: #selector(pressDown), for: [.touchDown, .touchDragEnter])
    addTarget(self, action: #selector(pressUp), for: [.touchUpInside, .touchUpOutside, .touchCancel, .touchDragExit])
  }

  /// Expand touch target up to 44×44pt in free space, disabled for Apple Pencil (§6.3).
  override func point(inside point: CGPoint, with event: UIEvent?) -> Bool {
    if bounds.contains(point) { return true }
    if let touches = event?.allTouches, touches.contains(where: { $0.type == .pencil }) {
      return false
    }
    let minSide: CGFloat = 44
    let dx = max(0, (minSide - bounds.width) * 0.5)
    let dy = max(0, (minSide - bounds.height) * 0.5)
    return bounds.insetBy(dx: -dx, dy: -dy).contains(point)
  }

  private var isIconOnly: Bool {
    let hasTitle = !(currentTitle ?? "").isEmpty || (configuration?.title?.isEmpty == false)
    return !hasTitle && (currentImage != nil || configuration?.image != nil)
  }

  @objc private func handleHover(_ g: UIHoverGestureRecognizer) {
    guard isIconOnly else { return }
    let active = (g.state == .began || g.state == .changed)
    guard active != isPointerHovered else { return }
    isPointerHovered = active
    let dur: TimeInterval = UIAccessibility.isReduceMotionEnabled ? 0 : 0.15
    if active {
      savedTint = tintColor
      let hoverColor = SFDesignTokens.iconHoverTint.resolvedColor(with: traitCollection)
      UIView.animate(withDuration: dur, delay: 0, options: [.curveEaseOut, .allowUserInteraction]) {
        self.imageView?.transform = CGAffineTransform(scaleX: 1.08, y: 1.08)
        self.tintColor = hoverColor
      }
    } else {
      let restore = savedTint
      UIView.animate(withDuration: dur, delay: 0, options: [.curveEaseOut, .allowUserInteraction]) {
        self.imageView?.transform = .identity
        if let restore { self.tintColor = restore }
      }
    }
  }

  @objc private func pressDown() {
    guard isIconOnly else { return }
    let dur: TimeInterval = UIAccessibility.isReduceMotionEnabled ? 0 : 0.10
    UIView.animate(withDuration: dur, delay: 0, options: [.curveEaseOut, .allowUserInteraction]) {
      self.transform = CGAffineTransform(scaleX: 0.92, y: 0.92)
    }
  }

  @objc private func pressUp() {
    guard isIconOnly else { return }
    let dur: TimeInterval = UIAccessibility.isReduceMotionEnabled ? 0 : 0.14
    UIView.animate(withDuration: dur, delay: 0, options: [.curveEaseOut, .allowUserInteraction]) {
      self.transform = .identity
    }
  }
}

/// Single-layer glass backdrop container for corner pills, tool dock, and presenter bars (§3.1 / §3.2).
/// Never stacks double blur; switches cleanly to solid fill under Reduce Transparency.
final class SampiGlassPillView: UIView {
  let stack = UIStackView()
  private let effectView = UIVisualEffectView(effect: nil)
  private let fallbackFill = UIView()
  var isolatesBackground = false

  override init(frame: CGRect) {
    super.init(frame: frame)
    layer.cornerCurve = .continuous
    fallbackFill.layer.cornerCurve = .continuous
    fallbackFill.isUserInteractionEnabled = false
    effectView.layer.cornerCurve = .continuous
    effectView.clipsToBounds = true
    effectView.isUserInteractionEnabled = false
    stack.translatesAutoresizingMaskIntoConstraints = false
    effectView.translatesAutoresizingMaskIntoConstraints = false
    fallbackFill.translatesAutoresizingMaskIntoConstraints = false

    addSubview(fallbackFill)
    addSubview(effectView)
    addSubview(stack)
    NSLayoutConstraint.activate([
      fallbackFill.leadingAnchor.constraint(equalTo: leadingAnchor),
      fallbackFill.trailingAnchor.constraint(equalTo: trailingAnchor),
      fallbackFill.topAnchor.constraint(equalTo: topAnchor),
      fallbackFill.bottomAnchor.constraint(equalTo: bottomAnchor),
      effectView.leadingAnchor.constraint(equalTo: leadingAnchor),
      effectView.trailingAnchor.constraint(equalTo: trailingAnchor),
      effectView.topAnchor.constraint(equalTo: topAnchor),
      effectView.bottomAnchor.constraint(equalTo: bottomAnchor),
      stack.leadingAnchor.constraint(equalTo: leadingAnchor),
      stack.trailingAnchor.constraint(equalTo: trailingAnchor),
      stack.topAnchor.constraint(equalTo: topAnchor),
      stack.bottomAnchor.constraint(equalTo: bottomAnchor),
    ])
    applyMaterial(solidColor: .white, borderColor: UIColor.black.withAlphaComponent(0.08), borderWidth: 0.5, shadowOpacity: 0.06)
  }

  required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

  func applyCornerRadius(_ r: CGFloat) {
    layer.cornerRadius = r
    fallbackFill.layer.cornerRadius = r
    effectView.layer.cornerRadius = r
  }

  func applyMaterial(
    solidColor: UIColor, borderColor: UIColor, borderWidth: CGFloat, shadowOpacity: Float = 0.07,
    interactive: Bool = true
  ) {
    let reduce = UIAccessibility.isReduceTransparencyEnabled
    let isDark = traitCollection.userInterfaceStyle == .dark
    if reduce {
      effectView.effect = nil
      effectView.isHidden = true
      fallbackFill.backgroundColor = solidColor.withAlphaComponent(1.0)
      fallbackFill.isHidden = false
    } else {
      let fx = SFDesignTokens.makeGlassEffect(interactive: interactive)
      effectView.effect = fx
      effectView.isHidden = (fx == nil)
      // Unified subtle translucent tint over single-layer glass.
      fallbackFill.backgroundColor = isolatesBackground ? solidColor.withAlphaComponent(0.86) : isDark
        ? UIColor(red: 0.137, green: 0.149, blue: 0.173, alpha: 0.18)
        : UIColor.white.withAlphaComponent(0.25)
      fallbackFill.isHidden = false
    }
    backgroundColor = .clear
    layer.borderColor = borderColor.cgColor
    layer.borderWidth = borderWidth
    layer.shadowColor = SFDesignTokens.shadowColor.cgColor
    layer.shadowOpacity = shadowOpacity
    layer.shadowRadius = 16
    layer.shadowOffset = CGSize(width: 0, height: 5)
  }
}

struct SFMotion {
  static func animatePresence(
    _ view: UIView, show: Bool, slideOffsetX: CGFloat = 0, slideOffsetY: CGFloat = 0, completion: (() -> Void)? = nil
  ) {
    let reduce = UIAccessibility.isReduceMotionEnabled
    if show {
      if !view.isHidden && view.alpha > 0.99 && view.transform == .identity {
        completion?()
        return
      }
      view.isHidden = false
      view.layer.removeAllAnimations()
      if reduce {
        view.alpha = 0
        view.transform = .identity
        UIView.animate(withDuration: 0.15, delay: 0, options: [.curveEaseOut, .beginFromCurrentState, .allowUserInteraction]) {
          view.alpha = 1
        } completion: { _ in completion?() }
      } else {
        view.alpha = 0
        let startTransform = CGAffineTransform(translationX: slideOffsetX, y: slideOffsetY).scaledBy(x: 0.96, y: 0.96)
        view.transform = startTransform
        let animator = UIViewPropertyAnimator(duration: 0.32, dampingRatio: 0.86) {
          view.alpha = 1
          view.transform = .identity
        }
        animator.addCompletion { _ in completion?() }
        animator.startAnimation()
      }
    } else {
      guard !view.isHidden else {
        completion?()
        return
      }
      view.layer.removeAllAnimations()
      if reduce {
        UIView.animate(withDuration: 0.15, delay: 0, options: [.curveEaseIn, .beginFromCurrentState]) {
          view.alpha = 0
        } completion: { _ in
          guard view.alpha < 0.05 else { completion?(); return }
          view.isHidden = true
          view.alpha = 1
          view.transform = .identity
          completion?()
        }
      } else {
        let endTransform = CGAffineTransform(translationX: slideOffsetX, y: slideOffsetY).scaledBy(x: 0.96, y: 0.96)
        let animator = UIViewPropertyAnimator(duration: 0.24, dampingRatio: 0.92) {
          view.alpha = 0
          view.transform = endTransform
        }
        animator.addCompletion { _ in
          if view.alpha < 0.05 {
            view.isHidden = true
            view.alpha = 1
            view.transform = .identity
          }
          completion?()
        }
        animator.startAnimation()
      }
    }
  }
}

struct SFGeoGebraCard: Identifiable, Codable, Equatable {
  let id: String
  var worldRect: CGRect
  var mode: String
  var ggbBase64: String
  var ggbAssetHash: String?
  var ggbByteCount: Int?
  var assetHash: String?
  var assetByteCount: Int?
  var updatedAt: TimeInterval

  init(
    id: String = UUID().uuidString,
    worldRect: CGRect,
    mode: String = "graphing",
    ggbBase64: String,
    updatedAt: TimeInterval = Date().timeIntervalSince1970
  ) {
    self.id = id
    self.worldRect = worldRect
    self.mode = mode
    self.ggbBase64 = ggbBase64
    self.updatedAt = updatedAt
  }
}
