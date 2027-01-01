import UIKit

/// Draws a textbook radical sign (hook + dip + rise + 1.2pt vinculum overbar)
/// covering its embedded radicand view.
final class SMRadicalView: UIView {
  let contentView: UIView
  private let radicalLayer = CAShapeLayer()
  var strokeColor: UIColor = .label {
    didSet { radicalLayer.strokeColor = strokeColor.cgColor }
  }
  private let leadWidth: CGFloat = 11
  private let topPad: CGFloat = 3.5
  private let rightPad: CGFloat = 2

  init(content: UIView, strokeColor: UIColor) {
    self.contentView = content
    self.strokeColor = strokeColor
    super.init(frame: .zero)
    backgroundColor = .clear
    radicalLayer.fillColor = UIColor.clear.cgColor
    radicalLayer.strokeColor = strokeColor.cgColor
    radicalLayer.lineWidth = 1.2
    radicalLayer.lineCap = .round
    radicalLayer.lineJoin = .round
    layer.addSublayer(radicalLayer)
    content.translatesAutoresizingMaskIntoConstraints = false
    addSubview(content)
    NSLayoutConstraint.activate([
      content.leadingAnchor.constraint(equalTo: leadingAnchor, constant: leadWidth),
      content.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -rightPad),
      content.topAnchor.constraint(equalTo: topAnchor, constant: topPad),
      content.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -1),
    ])
  }

  required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

  override func layoutSubviews() {
    super.layoutSubviews()
    guard bounds.width > leadWidth, bounds.height > topPad else { return }
    let w = bounds.width
    let h = bounds.height
    let barY: CGFloat = 1.2
    let p = UIBezierPath()
    p.move(to: CGPoint(x: 1, y: h * 0.56))
    p.addLine(to: CGPoint(x: 3.6, y: h * 0.52))
    p.addLine(to: CGPoint(x: 6.2, y: h - 1.2))
    p.addLine(to: CGPoint(x: leadWidth - 1.2, y: barY))
    p.addLine(to: CGPoint(x: w - 0.5, y: barY))
    radicalLayer.path = p.cgPath
  }
}

/// Accept touches on a formula or one of its controls, leaving the plot interactive elsewhere.
final class GeometryFormulas: UIView, UIGestureRecognizerDelegate {
  weak var host: UIViewController?
  var onChange: ((GeometryDocument, Bool) -> Void)?
  var onHighlight: (([String]) -> Void)?
  var onFraction: ((String?) -> Void)?
  var onEdit: ((Int) -> Void)?
  var evaluateConstant: ((String) -> Double?)?

  private struct ResultViews {
    let stack: UIStackView
    let eqLabel: UILabel
    let valueBtn: UIButton
    let constBadge: UIButton
    var wasConstant: Bool = false
    var exactView: UIView?
    var exactSource = ""
  }

  private struct ParamControl {
    let key: String
    let container: SampiGlassPillView
    let slider: UISlider
    let label: UIButton
    let chips: [(Double, UIButton)]
  }

  private static func mathFont(size: CGFloat, italic: Bool = false) -> UIFont {
    let candidates = italic
      ? ["STIXTwoText-Italic", "STIXGeneral-Italic", "Georgia-Italic"]
      : ["STIXTwoText", "STIXTwoMath-Regular", "STIXGeneral", "Georgia"]
    for name in candidates {
      if let font = UIFont(name: name, size: size) { return font }
    }
    return italic ? .italicSystemFont(ofSize: size) : .systemFont(ofSize: size)
  }

  private static func mathChipImage(_ tick: String) -> UIImage? {
    let renderScale: CGFloat = 3
    let numFont = mathFont(size: 9.5)
    let singleFont = mathFont(size: 12)
    let ink = UIColor.black

    func drawRadical(
      _ ctx: CGContext, radicand: String, font: UIFont, originX: CGFloat, topY: CGFloat
    ) -> CGFloat {
      let attrs: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: ink]
      let textSize = (radicand as NSString).size(withAttributes: attrs)
      let lead: CGFloat = 7.0
      let barY = topY + 0.8
      let botY = topY + textSize.height + 1.0
      ctx.saveGState()
      ctx.setStrokeColor(ink.cgColor)
      ctx.setLineWidth(1.0)
      ctx.setLineCap(.round)
      ctx.setLineJoin(.round)
      ctx.move(to: CGPoint(x: originX + 0.5, y: topY + textSize.height * 0.62))
      ctx.addLine(to: CGPoint(x: originX + 2.2, y: topY + textSize.height * 0.56))
      ctx.addLine(to: CGPoint(x: originX + 4.0, y: botY))
      ctx.addLine(to: CGPoint(x: originX + lead - 0.8, y: barY))
      ctx.addLine(to: CGPoint(x: originX + lead + textSize.width + 1.0, y: barY))
      ctx.strokePath()
      ctx.restoreGState()
      (radicand as NSString).draw(at: CGPoint(x: originX + lead, y: topY + 1.4), withAttributes: attrs)
      return lead + textSize.width + 1.5
    }

    func drawFraction(num: String, den: String, hasRadicalNum: Bool) -> UIImage {
      let numAttrs: [NSAttributedString.Key: Any] = [.font: numFont, .foregroundColor: ink]
      let denSize = (den as NSString).size(withAttributes: numAttrs)
      let numW: CGFloat = hasRadicalNum
        ? (7.0 + (num as NSString).size(withAttributes: numAttrs).width + 1.5)
        : (num as NSString).size(withAttributes: numAttrs).width
      let w = ceil(max(numW, denSize.width)) + 4
      let h: CGFloat = 27
      let barY: CGFloat = 14.5
      let format = UIGraphicsImageRendererFormat()
      format.scale = renderScale
      format.opaque = false
      let img = UIGraphicsImageRenderer(size: CGSize(width: w, height: h), format: format).image { rc in
        let ctx = rc.cgContext
        if hasRadicalNum {
          _ = drawRadical(ctx, radicand: num, font: numFont, originX: (w - numW) / 2, topY: 0.4)
        } else {
          let ns = (num as NSString).size(withAttributes: numAttrs)
          (num as NSString).draw(at: CGPoint(x: (w - ns.width) / 2, y: 0.4), withAttributes: numAttrs)
        }
        ctx.setStrokeColor(ink.cgColor)
        ctx.setLineWidth(1)
        ctx.move(to: CGPoint(x: 1.5, y: barY))
        ctx.addLine(to: CGPoint(x: w - 1.5, y: barY))
        ctx.strokePath()
        (den as NSString).draw(
          at: CGPoint(x: (w - denSize.width) / 2, y: barY + 0.8),
          withAttributes: numAttrs)
      }
      return img.withRenderingMode(.alwaysTemplate)
    }

    let format = UIGraphicsImageRendererFormat()
    format.scale = renderScale
    format.opaque = false
    switch tick {
    case "½":
      return drawFraction(num: "1", den: "2", hasRadicalNum: false)
    case "√2/2":
      return drawFraction(num: "2", den: "2", hasRadicalNum: true)
    case "√3/2":
      return drawFraction(num: "3", den: "2", hasRadicalNum: true)
    case "√3":
      let radSize = ("3" as NSString).size(withAttributes: [.font: singleFont])
      let w = ceil(7.0 + radSize.width + 3.0)
      let h: CGFloat = 20
      let img = UIGraphicsImageRenderer(size: CGSize(width: w, height: h), format: format).image { rc in
        _ = drawRadical(rc.cgContext, radicand: "3", font: singleFont, originX: 1, topY: (h - radSize.height) / 2 - 1)
      }
      return img.withRenderingMode(.alwaysTemplate)
    case "1":
      let attrs: [NSAttributedString.Key: Any] = [.font: singleFont, .foregroundColor: ink]
      let sz = ("1" as NSString).size(withAttributes: attrs)
      let w = ceil(sz.width) + 4
      let h: CGFloat = 20
      let img = UIGraphicsImageRenderer(size: CGSize(width: w, height: h), format: format).image { _ in
        ("1" as NSString).draw(at: CGPoint(x: (w - sz.width) / 2, y: (h - sz.height) / 2), withAttributes: attrs)
      }
      return img.withRenderingMode(.alwaysTemplate)
    default:
      return nil
    }
  }

  private final class FractionBarButton: UIButton {
    weak var numView: UIView?
    weak var denView: UIView?
    weak var ruleView: UIView?
    var ruleHeightConstraint: NSLayoutConstraint?
    var fractionExpr: String = ""
    private var savedColors: [ObjectIdentifier: UIColor] = [:]
    private var savedAttrTitles: [ObjectIdentifier: NSAttributedString] = [:]

    override func point(inside point: CGPoint, with event: UIEvent?) -> Bool {
      bounds.insetBy(dx: 0, dy: -12).contains(point)
    }

    func setHighlightedParts(_ active: Bool, blue: UIColor, red: UIColor, normalInk: UIColor) {
      if active {
        if savedColors.isEmpty && savedAttrTitles.isEmpty {
          captureColors(in: numView)
          captureColors(in: denView)
        }
        applyTint(blue, in: numView)
        applyTint(red, in: denView)
        ruleView?.backgroundColor = blue
        ruleHeightConstraint?.constant = 2.2
      } else {
        restoreColors(in: numView)
        restoreColors(in: denView)
        savedColors.removeAll()
        savedAttrTitles.removeAll()
        ruleView?.backgroundColor = normalInk
        ruleHeightConstraint?.constant = 1
      }
      superview?.layoutIfNeeded()
    }

    private func captureColors(in view: UIView?) {
      guard let view else { return }
      let id = ObjectIdentifier(view)
      if let label = view as? UILabel {
        savedColors[id] = label.textColor
      } else if let rad = view as? SMRadicalView {
        savedColors[id] = rad.strokeColor
      } else if let btn = view as? UIButton {
        if let attr = btn.attributedTitle(for: .normal) {
          savedAttrTitles[id] = attr
        } else {
          savedColors[id] = btn.titleColor(for: .normal)
        }
      }
      for sub in view.subviews { captureColors(in: sub) }
    }

    private func applyTint(_ color: UIColor, in view: UIView?) {
      guard let view else { return }
      if let label = view as? UILabel {
        label.textColor = color
      } else if let rad = view as? SMRadicalView {
        rad.strokeColor = color
      } else if let btn = view as? UIButton {
        if let attr = btn.attributedTitle(for: .normal) {
          let copy = NSMutableAttributedString(attributedString: attr)
          copy.addAttribute(.foregroundColor, value: color, range: NSRange(location: 0, length: copy.length))
          btn.setAttributedTitle(copy, for: .normal)
        } else {
          btn.setTitleColor(color, for: .normal)
        }
      }
      for sub in view.subviews { applyTint(color, in: sub) }
    }

    private func restoreColors(in view: UIView?) {
      guard let view else { return }
      let id = ObjectIdentifier(view)
      if let label = view as? UILabel, let old = savedColors[id] {
        label.textColor = old
      } else if let rad = view as? SMRadicalView, let old = savedColors[id] {
        rad.strokeColor = old
      } else if let btn = view as? UIButton {
        if let attr = savedAttrTitles[id] {
          btn.setAttributedTitle(attr, for: .normal)
        } else if let old = savedColors[id] {
          btn.setTitleColor(old, for: .normal)
        }
      }
      for sub in view.subviews { restoreColors(in: sub) }
    }
  }

  private var doc = GeometryDocument()
  private var data = GeometryFrame()
  private var panels: [Int: UIView] = [:]
  private var moreButtons: [Int: UIButton] = [:]
  private var outputs: [Int: ResultViews] = [:]
  private var controls: [ParamControl] = []
  private var signature: [String] = []
  private var dragIndex: Int?
  private var hoveredIndex: Int?
  private var activeFractionBar: FractionBarButton?
  private var start = CGPoint.zero
  private var originalTransform = CGAffineTransform.identity
  private var candidate: Int?
  private var divide = false
  private var dwell: Timer?
  private let alignGuide = CAShapeLayer()
  private var lastAlignedX: CGFloat?
  private let previewBox = UIView()
  private let preview = UILabel()
  private let haptic = UISelectionFeedbackGenerator()
  private var lastSnappedStop: [String: Double] = [:]
  var safeInsets = UIEdgeInsets(top: 12, left: 8, bottom: 12, right: 8)
  private var isDark = false
  private var paperColor: UIColor = .white
  private var ink: UIColor { isDark ? UIColor(white: 0.94, alpha: 1) : .label }
  private var accent: UIColor { isDark ? MathSVGIcon.colorFromHex("#60A5FA") : SFDesignTokens.brandAccent }
  private var errorRed: UIColor { isDark ? MathSVGIcon.colorFromHex("#F87171") : MathSVGIcon.colorFromHex("#DC2626") }
  private var mutedGray: UIColor { isDark ? MathSVGIcon.colorFromHex("#CBD5E1") : MathSVGIcon.colorFromHex("#94A3B8") }
  private var constantGreen: UIColor { isDark ? MathSVGIcon.colorFromHex("#34D399") : MathSVGIcon.colorFromHex("#047857") }
  private var plateBg: UIColor {
    isDark ? UIColor(red: 0.14, green: 0.16, blue: 0.20, alpha: 0.78) : UIColor.white.withAlphaComponent(0.78)
  }
  private var hoverPlateBg: UIColor {
    isDark ? UIColor(red: 0.14, green: 0.16, blue: 0.20, alpha: 0.76) : UIColor.white.withAlphaComponent(0.72)
  }
  private var plateBorderColor: UIColor {
    isDark ? UIColor.white.withAlphaComponent(0.14) : UIColor.black.withAlphaComponent(0.08)
  }
  private lazy var thumbImage: UIImage = {
    let size = CGSize(width: 16, height: 16)
    return UIGraphicsImageRenderer(size: size).image { ctx in
      let rect = CGRect(x: 1.5, y: 1.5, width: 13, height: 13)
      ctx.cgContext.setShadow(offset: CGSize(width: 0, height: 1), blur: 2, color: UIColor.black.withAlphaComponent(0.18).cgColor)
      ctx.cgContext.setFillColor(UIColor.white.cgColor)
      ctx.cgContext.fillEllipse(in: rect)
      ctx.cgContext.setStrokeColor(UIColor.black.withAlphaComponent(0.12).cgColor)
      ctx.cgContext.setLineWidth(0.5)
      ctx.cgContext.strokeEllipse(in: rect)
    }
  }()
  private var haloShadow: NSShadow {
    let s = NSShadow()
    s.shadowColor = isDark ? paperColor.withAlphaComponent(0.92) : UIColor.white.withAlphaComponent(0.95)
    s.shadowBlurRadius = 5
    s.shadowOffset = .zero
    return s
  }

  func applyTheme(isDark: Bool, paperColor: UIColor) {
    let changed = self.isDark != isDark || self.paperColor != paperColor
    self.isDark = isDark
    self.paperColor = paperColor
    if changed {
      signature.removeAll()
      render(doc, data, visibility: lastVisibility)
    }
  }
  private var lastVisibility = "visible"

  override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
    let hit = super.hitTest(point, with: event)
    return hit === self ? nil : hit
  }

  private func stack(_ axis: NSLayoutConstraint.Axis, spacing: CGFloat = 3) -> UIStackView {
    let v = UIStackView()
    v.axis = axis
    v.alignment = .center
    v.spacing = spacing
    return v
  }

  private func button(
    _ text: String, font: CGFloat = 12, color: UIColor = .secondaryLabel,
    action: @escaping (GeometryFormulas, UIButton) -> Void
  ) -> UIButton {
    let b = UIButton(type: .system)
    b.setTitle(text, for: .normal)
    b.setTitleColor(color, for: .normal)
    b.titleLabel?.font = .monospacedDigitSystemFont(ofSize: font, weight: .semibold)
    b.heightAnchor.constraint(greaterThanOrEqualToConstant: 27).isActive = true
    b.addAction(
      UIAction { [weak self, weak b] _ in
        if let self, let b { action(self, b) }
      }, for: .touchUpInside)
    return b
  }

  func render(_ model: GeometryDocument, _ frameData: GeometryFrame, visibility: String) {
    doc = model
    data = frameData
    lastVisibility = visibility
    let next =
      [visibility, isDark ? "dark" : "light"]
      + [String(doc.triangle)]
      + doc.cards.map {
        [
          $0.expr, String($0.large), String($0.sketch), String($0.temporary),
          data.results[$0.expr]?.params.joined(separator: ",") ?? "",
        ].joined(separator: "|")
      }
    if next != signature {
      signature = next
      cancelMerge()
      endAlignment()
      dragIndex = nil
      panels.values.forEach { $0.removeFromSuperview() }
      panels.removeAll()
      moreButtons.removeAll()
      outputs.removeAll()
      controls.removeAll()
      activeFractionBar = nil
      for (i, card) in doc.cards.enumerated() where !card.sketch || visibility != "hidden" {
        let panel = build(card, i)
        panel.alpha = card.sketch && visibility == "ghost" ? 0.2 : 1
        panel.isUserInteractionEnabled = panel.alpha > 0.5
        panels[i] = panel
        addSubview(panel)
      }
    }
    for (i, var out) in outputs {
      let card = doc.cards[i]
      let result = data.results[card.expr]
      let val = result?.value.map { SMDisplayPreferences.number($0) } ?? "未定义"
      let exact = result?.exact ?? ""
      let text = card.symbolic && !exact.isEmpty ? exact : val
      let hasError = result?.error != nil
      let locked = !hasError && result?.constant == true
      let font: CGFloat = card.large ? 26 : 19

      out.eqLabel.isHidden = hasError
      out.eqLabel.attributedText = NSAttributedString(
        string: "=",
        attributes: [
          .font: UIFont.systemFont(ofSize: font * 0.92, weight: .regular),
          .foregroundColor: mutedGray,
          .shadow: haloShadow,
        ])
      let valueColor = hasError ? errorRed : accent
      let valueTitle = hasError ? "检查算式" : text
      // The result remains a single toggle even when its contents use nested math views.
      let typeset = exact.contains("sqrt") || exact.contains { "/√^÷".contains($0) }
      let source = !hasError && card.symbolic && typeset ? exact : ""
      if source != out.exactSource {
        out.exactSource = source
        out.exactView?.removeFromSuperview()
        out.exactView = nil
        if !source.isEmpty {
          let tokens = tokenize(source)
          let math = expression(tokens, tokens.indices, i, font, 0)
          math.isUserInteractionEnabled = false
          math.translatesAutoresizingMaskIntoConstraints = false
          out.valueBtn.setAttributedTitle(nil, for: .normal)
          out.valueBtn.addSubview(math)
          NSLayoutConstraint.activate([
            math.leadingAnchor.constraint(equalTo: out.valueBtn.leadingAnchor),
            math.trailingAnchor.constraint(equalTo: out.valueBtn.trailingAnchor),
            math.topAnchor.constraint(equalTo: out.valueBtn.topAnchor),
            math.bottomAnchor.constraint(equalTo: out.valueBtn.bottomAnchor)
          ])
          out.exactView = math
        }
      }
      if source.isEmpty {
        out.valueBtn.setAttributedTitle(
          NSAttributedString(string: valueTitle, attributes: [
            .font: UIFont.monospacedDigitSystemFont(ofSize: font, weight: .bold),
            .foregroundColor: valueColor, .shadow: haloShadow,
          ]), for: .normal)
      }
      out.valueBtn.accessibilityLabel = "切换符号值 " + valueTitle

      if locked && !out.wasConstant {
        out.constBadge.isHidden = false
        out.constBadge.alpha = 0
        UIView.animate(withDuration: 0.24) { out.constBadge.alpha = 1 }
      } else if !locked {
        out.constBadge.isHidden = true
        out.constBadge.alpha = 0
      }
      out.wasConstant = locked
      outputs[i] = out
    }
    for control in controls {
      let value = doc.params[control.key] ?? 1
      let range = interval(control.key)
      if !control.slider.isTracking {
        control.slider.minimumValue = Float(range.0)
        control.slider.maximumValue = Float(range.1)
        control.slider.value = Float(value)
      }
      control.container.applyMaterial(
        solidColor: isDark ? UIColor(red: 0.137, green: 0.149, blue: 0.173, alpha: 1) : .white,
        borderColor: plateBorderColor,
        borderWidth: 0.5,
        shadowOpacity: isDark ? 0.25 : 0.06,
        interactive: false)
      control.label.setTitle("\(control.key) = " + SMDisplayPreferences.number(value), for: .normal)
      control.label.setTitleColor(ink, for: .normal)
      control.slider.minimumTrackTintColor = accent
      control.slider.maximumTrackTintColor = isDark ? UIColor.white.withAlphaComponent(0.16) : UIColor.black.withAlphaComponent(0.10)
      for (stop, chip) in control.chips {
        let hit = abs(value - stop) < 0.025
        let tint = hit ? accent : ink.withAlphaComponent(0.82)
        chip.backgroundColor = hit ? accent.withAlphaComponent(0.14) : .clear
        chip.tintColor = tint
        chip.setTitleColor(tint, for: .normal)
      }
    }
    setNeedsLayout()
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    var taken = [CGRect]()
    for i in doc.cards.indices {
      guard let panel = panels[i] else { continue }
      if dragIndex == i { continue }
      let size = panel.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize)
      let fit = min(1, max(0.1, (bounds.width - 12) / max(1, size.width)))
      panel.bounds = CGRect(origin: .zero, size: size)
      panel.transform = CGAffineTransform(scaleX: fit, y: fit)
      let card = doc.cards[i]
      var rect = panel.frame
      rect.origin = clamped(CGPoint(x: card.x, y: card.y), rect.size)
      for prior in taken where rect.intersects(prior) {
        if prior.maxY + rect.height + 12 < bounds.height { rect.origin.y = prior.maxY + 6 }
      }
      taken.append(rect)
      panel.center = CGPoint(x: rect.midX, y: rect.midY)
    }
  }

  private func clamped(_ p: CGPoint, _ size: CGSize) -> CGPoint {
    CGPoint(
      x: max(safeInsets.left, min(bounds.width - size.width - safeInsets.right, p.x)),
      y: max(safeInsets.top, min(bounds.height - size.height - safeInsets.bottom, p.y)))
  }

  func showExtremum(_ index: Int, minimum: Bool) {
    guard let panel = panels[index] else { return }
    panel.viewWithTag(5501)?.removeFromSuperview()
    let badge = UILabel()
    badge.tag = 5501
    badge.text = minimum ? "min" : "max"
    badge.font = .boldSystemFont(ofSize: 12)
    badge.textColor = .white
    badge.textAlignment = .center
    badge.backgroundColor = minimum ? .systemTeal : .systemOrange
    badge.layer.cornerRadius = 10
    badge.clipsToBounds = true
    panel.addSubview(badge)
    badge.frame = CGRect(x: panel.bounds.width - 32, y: -6, width: 38, height: 20)
    UIView.animate(withDuration: 0.25, delay: 0.85, options: [], animations: {
      badge.alpha = 0
    }, completion: { _ in badge.removeFromSuperview() })
  }

  private func build(_ card: GeometryCard, _ i: Int) -> UIView {
    let root = stack(.vertical, spacing: 4)
    root.alignment = .leading
    root.backgroundColor = .clear
    root.layer.cornerRadius = 12
    root.layer.cornerCurve = .continuous
    root.layer.borderWidth = 0
    root.layer.borderColor = plateBorderColor.cgColor
    let edit = UITapGestureRecognizer(target: self, action: #selector(editCard))
    edit.numberOfTapsRequired = 2
    root.addGestureRecognizer(edit)
    root.isLayoutMarginsRelativeArrangement = true
    root.layoutMargins = UIEdgeInsets(top: 4, left: 8, bottom: 4, right: 6)
    let drag = UIPanGestureRecognizer(target: self, action: #selector(dragFormula(_:)))
    drag.delegate = self
    root.addGestureRecognizer(drag)
    root.addGestureRecognizer(
      UIHoverGestureRecognizer(target: self, action: #selector(hoverFormula(_:))))
    root.tag = i
    let tools = stack(.horizontal, spacing: 7)
    tools.addArrangedSubview(
      button(card.large ? "A−" : "A+") { me, _ in
        me.doc.cards[i].large.toggle()
        me.publish()
      })
    tools.addArrangedSubview(
      button("绘函数", color: accent) { me, _ in
        me.doc.main = card.expr
        if me.doc.compare == card.expr { me.doc.compare = "" }
        me.publish()
      })
    tools.addArrangedSubview(
      button(card.sketch ? "草图" : "正式") { me, _ in
        me.doc.cards[i].sketch.toggle()
        me.publish()
      })
    tools.addArrangedSubview(
      button(card.temporary ? "仅本镜" : "延续", color: card.temporary ? accent : .secondaryLabel)
      { me, _ in
        me.doc.cards[i].temporary.toggle()
        me.publish()
      })
    tools.addArrangedSubview(button("编辑") { me, _ in me.onEdit?(i) })
    tools.addArrangedSubview(
      button("×", font: 17) { me, _ in
        me.remove(i)
        me.publish()
      })
    let more = SFDesignTokens.button()
    more.setImage(
      UIImage(systemName: "ellipsis.circle", withConfiguration: UIImage.SymbolConfiguration(pointSize: 15, weight: .medium)),
      for: .normal)
    more.tintColor = .secondaryLabel
    more.alpha = 0.28
    more.widthAnchor.constraint(equalToConstant: 28).isActive = true
    more.heightAnchor.constraint(equalToConstant: 28).isActive = true
    more.accessibilityLabel = "算式操作"
    more.showsMenuAsPrimaryAction = true
    more.menu = UIMenu(children: tools.arrangedSubviews.compactMap { v -> UIAction? in
      guard let b = v as? UIButton, let title = b.currentTitle else { return nil }
      return UIAction(title: title == "×" ? "移除算式" : title, attributes: title == "×" ? .destructive : []) { _ in
        b.sendActions(for: .touchUpInside)
      }
    })
    moreButtons[i] = more

    let line = stack(.horizontal, spacing: 6)
    line.alignment = .center
    let font: CGFloat = card.large ? 26 : 19
    let tokens = tokenize(card.expr)
    line.addArrangedSubview(expression(tokens, 0..<tokens.count, i, font, 0))

    let toggleExact: (GeometryFormulas, UIButton) -> Void = { me, _ in
      if me.data.results[card.expr]?.error != nil {
        me.onEdit?(i)
        return
      }
      me.doc.cards[i].symbolic.toggle()
      me.publish()
    }
    let resultRow = stack(.horizontal, spacing: 4)
    resultRow.alignment = .center
    let eqLabel = UILabel()
    eqLabel.attributedText = NSAttributedString(
      string: "=",
      attributes: [
        .font: Self.mathFont(size: font * 0.94),
        .foregroundColor: mutedGray,
        .shadow: haloShadow,
      ])
    let valueBtn = button("", font: font, color: accent, action: toggleExact)
    let constBadge = SFDesignTokens.button()
    constBadge.setAttributedTitle(
      NSAttributedString(
        string: "定值",
        attributes: [
          .font: UIFont.systemFont(ofSize: 11.5, weight: .semibold),
          .foregroundColor: constantGreen,
          .shadow: haloShadow,
        ]),
      for: .normal)
    constBadge.isHidden = true
    constBadge.alpha = 0
    constBadge.accessibilityLabel = "切换精确值"
    constBadge.addAction(
      UIAction { [weak self, weak constBadge] _ in
        if let self, let constBadge { toggleExact(self, constBadge) }
      }, for: .touchUpInside)
    resultRow.addArrangedSubview(eqLabel)
    resultRow.addArrangedSubview(valueBtn)
    resultRow.setCustomSpacing(6, after: valueBtn)
    resultRow.addArrangedSubview(constBadge)
    outputs[i] = ResultViews(stack: resultRow, eqLabel: eqLabel, valueBtn: valueBtn, constBadge: constBadge)

    line.addArrangedSubview(resultRow)
    line.addArrangedSubview(more)
    root.addArrangedSubview(line)

    for key in data.results[card.expr]?.params ?? [] {
      let glassBar = SampiGlassPillView()
      glassBar.isolatesBackground = true
      glassBar.applyCornerRadius(18)
      glassBar.applyMaterial(
        solidColor: isDark ? UIColor(red: 0.137, green: 0.149, blue: 0.173, alpha: 1) : .white,
        borderColor: plateBorderColor,
        borderWidth: 0.5,
        shadowOpacity: isDark ? 0.25 : 0.06,
        interactive: false)
      glassBar.heightAnchor.constraint(equalToConstant: 36).isActive = true
      let row = glassBar.stack
      row.axis = .horizontal
      row.alignment = .center
      row.spacing = 4
      row.isLayoutMarginsRelativeArrangement = true
      row.layoutMargins = UIEdgeInsets(top: 4, left: 4, bottom: 4, right: 4)

      let label = button(key, font: 11.5, color: ink) { me, _ in me.editParameter(key) }
      label.setContentCompressionResistancePriority(.required, for: .horizontal)
      let slider = UISlider()
      slider.minimumTrackTintColor = accent
      slider.maximumTrackTintColor = isDark ? UIColor.white.withAlphaComponent(0.16) : UIColor.black.withAlphaComponent(0.10)
      slider.setThumbImage(thumbImage, for: .normal)
      slider.accessibilityLabel = "参数 " + key
      slider.widthAnchor.constraint(equalToConstant: 96).isActive = true
      slider.addAction(UIAction { [weak self] _ in self?.haptic.prepare() }, for: .touchDown)
      slider.addAction(
        UIAction { [weak self, weak slider] _ in
          guard let self, let slider else { return }
          let x = Double(slider.value)
          let stops = [0.5, sqrt(2.0) / 2, sqrt(3.0) / 2, 1, sqrt(3.0)]
          if let snapped = stops.first(where: { abs($0 - x) < 0.025 }) {
            if self.lastSnappedStop[key] != snapped {
              self.lastSnappedStop[key] = snapped
              if SMDisplayPreferences.haptics() { self.haptic.selectionChanged() }
              self.haptic.prepare()
            }
            self.doc.params[key] = snapped
          } else {
            self.lastSnappedStop[key] = nil
            self.doc.params[key] = x
          }
          self.publish(!slider.isTracking)
        }, for: .valueChanged)
      slider.addAction(
        UIAction { [weak self] _ in
          self?.lastSnappedStop[key] = nil
          self?.publish()
        },
        for: [.touchUpInside, .touchUpOutside, .touchCancel])
      row.addArrangedSubview(label)
      row.addArrangedSubview(slider)

      let chipDefs: [(String, Double)] = [
        ("½", 0.5),
        ("√2/2", sqrt(2.0) / 2),
        ("√3/2", sqrt(3.0) / 2),
        ("1", 1.0),
        ("√3", sqrt(3.0)),
      ]
      var chips = [(Double, UIButton)]()
      for (tick, stopVal) in chipDefs {
        let chip = SFDesignTokens.button()
        if let img = Self.mathChipImage(tick) {
          chip.setImage(img, for: .normal)
          chip.imageView?.contentMode = .scaleAspectFit
          chip.contentEdgeInsets = UIEdgeInsets(top: 0, left: 6, bottom: 0, right: 6)
        } else {
          chip.setTitle(tick, for: .normal)
          chip.titleLabel?.font = Self.mathFont(size: 11.5)
          chip.contentEdgeInsets = UIEdgeInsets(top: 0, left: 7, bottom: 0, right: 7)
        }
        chip.accessibilityLabel = tick
        chip.layer.cornerRadius = 14
        chip.layer.cornerCurve = .continuous
        chip.backgroundColor = .clear
        chip.tintColor = isDark ? mutedGray : .secondaryLabel
        chip.setTitleColor(isDark ? mutedGray : .secondaryLabel, for: .normal)
        chip.widthAnchor.constraint(greaterThanOrEqualToConstant: 28).isActive = true
        chip.heightAnchor.constraint(equalToConstant: 28).isActive = true
        chip.addAction(
          UIAction { [weak self] _ in
            guard let self else { return }
            self.setParameter(key, stopVal)
          }, for: .touchUpInside)
        chips.append((stopVal, chip))
        row.addArrangedSubview(chip)
      }
      controls.append(ParamControl(key: key, container: glassBar, slider: slider, label: label, chips: chips))
      root.addArrangedSubview(glassBar)
    }
    return root
  }

  private func setCardHighlighted(_ index: Int, active: Bool) {
    guard let panel = panels[index] else { return }
    let more = moreButtons[index]
    UIView.animate(withDuration: 0.16, delay: 0, options: [.allowUserInteraction, .curveEaseOut]) {
      panel.backgroundColor = active ? self.hoverPlateBg : .clear
      panel.layer.borderColor = self.plateBorderColor.cgColor
      panel.layer.borderWidth = active ? 0.5 : 0
      more?.alpha = active ? 1.0 : 0.28
    }
  }

  private func constant(_ raw: String) -> Double? {
    let text = raw.replacingOccurrences(of: "sqrt", with: "√").replacingOccurrences(
      of: "pi", with: "π")
    guard text.allSatisfy({ !$0.isLetter || $0 == "π" || $0 == "e" }) else { return nil }
    return Double(text) ?? evaluateConstant?(text)
  }

  private func interval(_ k: String) -> (Double, Double) {
    if let r = doc.ranges[k], r.count == 2, r[0] < r[1] { return (r[0], r[1]) }
    if k == "k" { return (0, 2) }
    return k == "c" ? (-10, 10) : (-3, 3)
  }

  private func setParameter(_ key: String, _ x: Double) {
    guard x.isFinite && abs(x) <= 1e6 else {
      invalid()
      return
    }
    let (lo, hi) = interval(key)
    doc.ranges[key] = [min(lo, x), max(hi, x)]
    doc.params[key] = x
    publish()
  }

  private func editParameter(_ key: String) {
    let (lo, hi) = interval(key)
    let alert = UIAlertController(
      title: "参数 " + key, message: "数值、下限与上限，可输入分数和根式", preferredStyle: .alert)
    for x in [doc.params[key] ?? 1, lo, hi] {
      alert.addTextField {
        $0.text = String(x)
        $0.autocorrectionType = .no
      }
    }
    alert.addAction(UIAlertAction(title: "取消", style: .cancel))
    alert.addAction(
      UIAlertAction(title: "应用", style: .default) { [weak self, weak alert] _ in
        guard let self, let fields = alert?.textFields else { return }
        let values = fields.compactMap { f -> Double? in
          let s = f.text ?? ""
          return self.constant(s)
        }
        guard values.count == 3, values.allSatisfy({ $0.isFinite && abs($0) <= 1e6 }),
          Float(values[2]) > Float(values[1])
        else {
          self.invalid()
          return
        }
        self.doc.ranges[key] = [values[1], values[2]]
        self.setParameter(key, values[0])
      })
    host?.present(alert, animated: true)
  }

  private func invalid() {
    let a = UIAlertController(title: "无法应用", message: "请检查数值、分母及范围上限。", preferredStyle: .alert)
    a.addAction(UIAlertAction(title: "确定", style: .default))
    host?.present(a, animated: true)
  }

  private func publish(_ ended: Bool = true) { onChange?(doc, ended) }

  private func replace(_ i: Int, _ expression: String) {
    let old = doc.cards[i].expr
    doc.cards[i].expr = expression
    if doc.main == old { doc.main = expression }
    if doc.compare == old { doc.compare = expression }
    if doc.compare == doc.main { doc.compare = "" }
    publish()
  }

  private func remove(_ i: Int) {
    let expr = doc.cards.remove(at: i).expr
    guard !doc.cards.contains(where: { $0.expr == expr }) else { return }
    if doc.compare == expr { doc.compare = "" }
    if doc.main == expr {
      doc.main = doc.compare
      doc.compare = ""
    }
  }

  func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch)
    -> Bool
  {
    var node = touch.view
    while let v = node {
      if v is UISlider { return false }
      node = v.superview
    }
    return true
  }

  private func attributedMathText(
    _ raw: String, size: CGFloat, italic: Bool, color: UIColor
  ) -> NSAttributedString {
    let baseFont = Self.mathFont(size: size, italic: italic)
    let scriptFont = Self.mathFont(size: size * 0.72, italic: italic)
    let supMap: [Character: String] = ["⁰": "0", "¹": "1", "²": "2", "³": "3", "⁴": "4", "⁵": "5", "⁶": "6", "⁷": "7", "⁸": "8", "⁹": "9"]
    let subMap: [Character: String] = ["₀": "0", "₁": "1", "₂": "2", "₃": "3", "₄": "4", "₅": "5", "₆": "6", "₇": "7", "₈": "8", "₉": "9"]
    let out = NSMutableAttributedString()
    let chars = Array(raw)
    var idx = 0
    while idx < chars.count {
      let ch = chars[idx]
      if let digit = supMap[ch] {
        out.append(NSAttributedString(string: digit, attributes: [
          .font: scriptFont, .foregroundColor: color,
          .baselineOffset: size * 0.36, .shadow: haloShadow,
        ]))
        idx += 1
      } else if let digit = subMap[ch] {
        out.append(NSAttributedString(string: digit, attributes: [
          .font: scriptFont, .foregroundColor: color,
          .baselineOffset: -size * 0.18, .shadow: haloShadow,
        ]))
        idx += 1
      } else if ch == "△" && idx > 0 && chars[idx - 1] == "S" {
        let tail = String(chars[idx...])
        out.append(NSAttributedString(string: tail, attributes: [
          .font: scriptFont, .foregroundColor: color,
          .baselineOffset: -size * 0.18, .shadow: haloShadow,
        ]))
        break
      } else {
        out.append(NSAttributedString(string: String(ch), attributes: [
          .font: baseFont, .foregroundColor: color, .shadow: haloShadow,
        ]))
        idx += 1
      }
    }
    return out
  }

  private func cancelMerge() {
    dwell?.invalidate()
    dwell = nil
    candidate = nil
    previewBox.removeFromSuperview()
  }

  private func endAlignment() {
    lastAlignedX = nil
    guard alignGuide.superlayer != nil, alignGuide.opacity > 0 else { return }
    let fade = CABasicAnimation(keyPath: "opacity")
    fade.fromValue = 1
    fade.toValue = 0
    fade.duration = 0.18
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    alignGuide.opacity = 0
    CATransaction.commit()
    alignGuide.add(fade, forKey: "fade")
  }

  private func clearActiveFractionBar() {
    if let bar = activeFractionBar {
      bar.setHighlightedParts(false, blue: accent, red: errorRed, normalInk: ink)
      activeFractionBar = nil
    }
  }

  @objc private func hoverFormula(_ hover: UIHoverGestureRecognizer) {
    guard let v = hover.view, doc.cards.indices.contains(v.tag) else { return }
    let idx = v.tag
    switch hover.state {
    case .began, .changed:
      if hoveredIndex != idx {
        if let prev = hoveredIndex { setCardHighlighted(prev, active: false) }
        hoveredIndex = idx
        setCardHighlighted(idx, active: true)
      }
      let loc = hover.location(in: v)
      let hitView = v.hitTest(loc, with: nil)
      if let bar = hitView as? FractionBarButton {
        if activeFractionBar !== bar {
          clearActiveFractionBar()
          activeFractionBar = bar
          bar.setHighlightedParts(true, blue: accent, red: errorRed, normalInk: ink)
        }
        onFraction?(bar.fractionExpr)
        onHighlight?([])
        return
      }
      clearActiveFractionBar()
      if let button = hitView as? UIButton, let name = button.currentTitle, data.metrics[name] != nil {
        onHighlight?([name])
        return
      }
      let expression = doc.cards[idx].expr
      onFraction?(expression)
      onHighlight?(data.metrics.keys.filter { expression.contains($0) })
    default:
      clearActiveFractionBar()
      if hoveredIndex == idx {
        hoveredIndex = nil
        if dragIndex != idx { setCardHighlighted(idx, active: false) }
      }
      onHighlight?([])
      onFraction?(nil)
    }
  }

  @objc private func editCard(_ g: UITapGestureRecognizer) {
    if let i = g.view?.tag { onEdit?(i) }
  }

  @objc private func dragFormula(_ gesture: UIPanGestureRecognizer) {
    guard let panel = gesture.view else { return }
    let i = panel.tag
    switch gesture.state {
    case .began:
      dragIndex = i
      start = panel.frame.origin
      originalTransform = panel.transform
      setCardHighlighted(i, active: true)
      haptic.prepare()
      bringSubviewToFront(panel)
    case .changed:
      let delta = gesture.translation(in: self)
      var p = clamped(CGPoint(x: start.x + delta.x, y: start.y + delta.y), panel.frame.size)
      let edges = panels.compactMap { j, v -> CGFloat? in
        guard j != i, !v.isHidden, v.alpha > 0.5 else { return nil }
        return v.frame.minX
      }
      if let ax = edges.min(by: { abs(p.x - $0) < abs(p.x - $1) }), abs(p.x - ax) < 8 {
        p.x = ax
        let path = UIBezierPath()
        path.move(to: CGPoint(x: ax, y: 0))
        path.addLine(to: CGPoint(x: ax, y: bounds.height))
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        alignGuide.removeAnimation(forKey: "fade")
        alignGuide.opacity = 1
        alignGuide.strokeColor = accent.withAlphaComponent(0.55).cgColor
        alignGuide.lineDashPattern = [4, 4]
        alignGuide.path = path.cgPath
        if alignGuide.superlayer == nil { layer.addSublayer(alignGuide) }
        CATransaction.commit()
        if lastAlignedX != ax {
          lastAlignedX = ax
          if SMDisplayPreferences.haptics() { haptic.selectionChanged() }
          haptic.prepare()
        }
      } else {
        alignGuide.removeFromSuperlayer()
        lastAlignedX = nil
      }
      panel.layer.setAffineTransform(originalTransform.concatenating(CGAffineTransform(translationX: p.x - start.x, y: p.y - start.y)))
      var target: Int?
      var bottom = false
      for (j, v) in panels where j != i {
        let r = v.frame
        guard !v.isHidden, v.alpha > 0.5 else { continue }
        if abs(panel.frame.midX - r.midX) < max(70, r.width * 0.65),
          (-10...56).contains(panel.frame.midY - r.maxY)
        {
          target = j
          bottom = true
          break
        }
        if abs(panel.frame.midY - r.midY) < 34, (-10...90).contains(panel.frame.midX - r.maxX) {
          target = j
          break
        }
      }
      if target == candidate && bottom == divide { return }
      cancelMerge()
      guard let j = target else { return }
      candidate = j
      divide = bottom
      let timer = Timer(timeInterval: 0.28, repeats: false) { [weak self] _ in
        guard let self, let v = self.panels[j] else { return }
        if SMDisplayPreferences.haptics() { self.haptic.selectionChanged() }
        self.haptic.prepare()
        self.preview.text = self.divide ? "松开合并成分式" : "松开相加"
        self.preview.textAlignment = .center
        self.preview.textColor = .white
        self.preview.font = .systemFont(ofSize: 12.5, weight: .semibold)
        self.preview.backgroundColor = self.accent.withAlphaComponent(0.90)
        self.preview.layer.cornerRadius = 15
        self.preview.layer.cornerCurve = .continuous
        self.preview.clipsToBounds = true
        let textSize = self.preview.sizeThatFits(CGSize(width: 260, height: 30))
        let pillSize = CGSize(width: textSize.width + 24, height: 30)
        self.preview.frame = CGRect(origin: .zero, size: pillSize)
        self.previewBox.frame = CGRect(
          origin: self.clamped(CGPoint(x: v.frame.minX, y: v.frame.minY - 36), pillSize),
          size: pillSize)
        self.previewBox.clipsToBounds = false
        self.previewBox.layer.shadowColor = SFDesignTokens.shadowColor.cgColor
        self.previewBox.layer.shadowOpacity = 0.20
        self.previewBox.layer.shadowRadius = 12
        self.previewBox.layer.shadowOffset = CGSize(width: 0, height: 4)
        if self.preview.superview !== self.previewBox {
          self.previewBox.addSubview(self.preview)
        }
        self.addSubview(self.previewBox)
      }
      dwell = timer
      RunLoop.main.add(timer, forMode: .common)
    case .ended:
      endAlignment()
      dragIndex = nil
      if hoveredIndex != i { setCardHighlighted(i, active: false) }
      defer { cancelMerge() }
      if let j = candidate, previewBox.superview != nil {
        let combined =
          "(" + doc.cards[j].expr + ")" + (divide ? "/" : "+") + "(" + doc.cards[i].expr + ")"
        let source = doc.cards[i].expr
        if doc.main == source { doc.main = combined }
        if doc.compare == source { doc.compare = combined }
        remove(i)
        replace(j > i ? j - 1 : j, combined)
      } else {
        doc.cards[i].x = panel.frame.minX
        doc.cards[i].y = panel.frame.minY
        publish()
      }
    case .cancelled, .failed:
      endAlignment()
      dragIndex = nil
      if hoveredIndex != i { setCardHighlighted(i, active: false) }
      cancelMerge()
      setNeedsLayout()
    default: break
    }
  }
}

extension GeometryFormulas {
  /// Keep token spans for local edits. All evaluation and dimension inference lives in Rust.
  fileprivate func tokenize(_ raw: String) -> [String] {
    let text = raw.replacingOccurrences(of: " ", with: "")
      .replacingOccurrences(of: "·", with: "*").replacingOccurrences(of: "×", with: "*")
      .replacingOccurrences(of: "÷", with: "/").replacingOccurrences(of: "−", with: "-")
    let names = (Array(data.metrics.keys) + ["sqrt", "abs", "sin", "cos", "tan"]).sorted {
      $0.count > $1.count
    }
    var rest = text[...]
    var tokens = [String]()
    while let first = rest.first {
      if let name = names.first(where: { rest.hasPrefix($0) }) {
        tokens.append(name)
        rest = rest.dropFirst(name.count)
      } else if first.isNumber || first == "." {
        let num = rest.prefix { $0.isNumber || $0 == "." }
        tokens.append(String(num))
        rest = rest.dropFirst(num.count)
      } else {
        tokens.append(String(first))
        rest = rest.dropFirst()
      }
    }
    return tokens
  }

  fileprivate func expression(
    _ tokens: [String], _ range: Range<Int>, _ i: Int, _ font: CGFloat, _ depth: Int
  ) -> UIView {
    let row = stack(.horizontal, spacing: 2)
    if range.isEmpty || range.count > 96 || depth > 14 {
      row.addArrangedSubview(
        button(String(tokens[range].joined().prefix(36)), font: font, color: accent) { me, _ in
          me.onEdit?(i)
        })
      return row
    }
    var level = 0
    var root: Int?
    var rank = 10
    let ranks = ["+": 1, "-": 1, "*": 2, "/": 2, "^": 3]
    for n in range {
      let token = tokens[n]
      if token == "(" { level += 1 }
      if token == ")" { level -= 1 }
      if level == 0, let r = ranks[token], r <= rank, n > range.lowerBound,
        n + 1 < range.upperBound,
        ranks[tokens[n - 1]] == nil, tokens[n - 1] != "√"
      {
        rank = r
        root = n
      }
    }
    if let n = root {
      let lhs = range.lowerBound..<n
      let rhs = (n + 1)..<range.upperBound
      let op = tokens[n]
      if op == "/" {
        let fraction = stack(.vertical, spacing: 0)
        let numView = expression(tokens, lhs, i, max(14, font * 0.92), depth + 1)
        let denView = expression(tokens, rhs, i, max(14, font * 0.92), depth + 1)
        fraction.addArrangedSubview(numView)
        let line = FractionBarButton(type: .system)
        line.numView = numView
        line.denView = denView
        line.fractionExpr = tokens.joined()
        line.accessibilityLabel = "分式操作"
        line.heightAnchor.constraint(equalToConstant: 7).isActive = true
        let rule = UIView()
        rule.backgroundColor = ink
        rule.layer.cornerRadius = 0.5
        rule.translatesAutoresizingMaskIntoConstraints = false
        rule.isUserInteractionEnabled = false
        line.addSubview(rule)
        let ruleH = rule.heightAnchor.constraint(equalToConstant: 1)
        line.ruleView = rule
        line.ruleHeightConstraint = ruleH
        NSLayoutConstraint.activate([
          rule.leadingAnchor.constraint(equalTo: line.leadingAnchor),
          rule.trailingAnchor.constraint(equalTo: line.trailingAnchor),
          rule.centerYAnchor.constraint(equalTo: line.centerYAnchor),
          ruleH,
        ])
        line.addAction(
          UIAction { [weak self, weak line] _ in
            guard let self, let line else { return }
            self.activeFractionBar = line
            line.setHighlightedParts(true, blue: self.accent, red: self.errorRed, normalInk: self.ink)
            self.onFraction?(line.fractionExpr)
          }, for: .touchDown)
        line.addAction(
          UIAction { [weak self, weak line] _ in
            guard let self else { return }
            line?.setHighlightedParts(false, blue: self.accent, red: self.errorRed, normalInk: self.ink)
            if self.activeFractionBar === line { self.activeFractionBar = nil }
            self.onFraction?(nil)
          }, for: [.touchUpInside, .touchCancel, .touchUpOutside, .menuActionTriggered])
        let a = tokens[lhs].joined()
        let b = tokens[rhs].joined()
        line.showsMenuAsPrimaryAction = true
        line.menu = UIMenu(children: [
          UIAction(title: "分子分母互换") { [weak self] _ in
            self?.change(tokens, range, "(\(b))/(\(a))", i)
          },
          UIAction(title: "拆分为两条") { [weak self] _ in
            guard let self else { return }
            var extra = self.doc.cards[i]
            extra.id = nil
            extra.expr = b
            extra.y += 110
            self.doc.cards.append(extra)
            self.replace(i, a)
          },
          UIAction(title: "改为加法") { [weak self] _ in
            self?.change(tokens, range, "((\(a))+(\(b)))", i)
          },
          UIAction(title: "自由编辑") { [weak self] _ in self?.onEdit?(i) },
        ])
        fraction.addArrangedSubview(line)
        line.widthAnchor.constraint(equalTo: fraction.widthAnchor).isActive = true
        fraction.addArrangedSubview(denView)
        return fraction
      }
      row.addArrangedSubview(expression(tokens, lhs, i, font, depth + 1))
      if op == "^" {
        let power = expression(tokens, rhs, i, max(10, font * 0.68), depth + 1)
        let raised = stack(.vertical, spacing: 0)
        raised.addArrangedSubview(power)
        let spacer = UIView()
        spacer.heightAnchor.constraint(equalToConstant: font * 0.9).isActive = true
        raised.addArrangedSubview(spacer)
        row.spacing = 0
        row.addArrangedSubview(raised)
        return row
      }
      let symbol = op == "*" ? "·" : op
      row.addArrangedSubview(
        button(symbol, font: font, color: ink) { me, _ in
          let next = ["+": "-", "-": "*", "*": "/", "^": "+"][op] ?? "+"
          me.change(tokens, range, "((\(tokens[lhs].joined()))\(next)(\(tokens[rhs].joined())))", i)
        })
      row.addArrangedSubview(expression(tokens, rhs, i, font, depth + 1))
      return row
    }

    var n = range.lowerBound
    while n < range.upperBound {
      let word = tokens[n]
      if word == "sqrt" || word == "√" {
        if n + 1 < range.upperBound && tokens[n + 1] == "(" {
          var end = n + 2
          var balance = 1
          while end < range.upperBound {
            if tokens[end] == "(" { balance += 1 }
            if tokens[end] == ")" { balance -= 1 }
            if balance == 0 { break }
            end += 1
          }
          if end < range.upperBound {
            let inner = expression(tokens, (n + 2)..<end, i, max(13, font * 0.94), depth + 1)
            row.addArrangedSubview(SMRadicalView(content: inner, strokeColor: ink))
            n = end + 1
            continue
          }
        } else if n + 1 < range.upperBound {
          let inner = expression(tokens, (n + 1)..<(n + 2), i, max(13, font * 0.94), depth + 1)
          row.addArrangedSubview(SMRadicalView(content: inner, strokeColor: ink))
          n += 2
          continue
        }
      }
      if word == "(" {
        var end = n + 1
        var balance = 1
        while end < range.upperBound {
          if tokens[end] == ")" { balance -= 1 }
          if tokens[end] == "(" { balance += 1 }
          if balance == 0 { break }
          end += 1
        }
        if end < range.upperBound {
          let parentOp =
            (n > 0 && ["*", "^", "-"].contains(tokens[n - 1]))
            || (end + 1 < tokens.count && ["*", "^"].contains(tokens[end + 1]))
          let wrap =
            n != range.lowerBound || end + 1 != range.upperBound || (parentOp && end - n > 2)
          if wrap { row.addArrangedSubview(literal("(", font)) }
          row.addArrangedSubview(expression(tokens, (n + 1)..<end, i, font, depth + 1))
          if wrap { row.addArrangedSubview(literal(")", font)) }
          n = end + 1
          continue
        }
      }
      if data.metrics.keys.contains(word) {
        let ref = UIButton(type: .system)
        ref.setAttributedTitle(attributedMathText(word, size: font, italic: true, color: accent), for: .normal)
        ref.showsMenuAsPrimaryAction = true
        ref.menu = refMenu(tokens, n, i)
        row.addArrangedSubview(ref)
      } else {
        row.addArrangedSubview(literal(word, font))
      }
      n += 1
    }
    return row
  }

  fileprivate func literal(_ text: String, _ size: CGFloat) -> UIView {
    let label = UILabel()
    label.attributedText = attributedMathText(text, size: size, italic: false, color: ink)
    return label
  }

  fileprivate func change(_ tokens: [String], _ range: Range<Int>, _ replacement: String, _ i: Int)
  {
    var updated = tokens
    updated.replaceSubrange(range, with: [replacement])
    replace(i, updated.joined())
  }

  fileprivate func refMenu(_ tokens: [String], _ n: Int, _ i: Int) -> UIMenu {
    let name = tokens[n]
    var begin = n
    // Replace a previously entered scalar coefficient, preserving the variable and power.
    if n >= 2, tokens[n - 1] == "*" {
      var p = n - 2
      if tokens[p] == ")" {
        var level = 1
        while level > 0 && p > 0 {
          p -= 1
          if tokens[p] == ")" { level += 1 }
          if tokens[p] == "(" { level -= 1 }
        }
      }
      let coeff = tokens[p..<(n - 1)].joined()
      if coeff == "k" || Double(coeff) != nil || constant(coeff) != nil { begin = p }
    }
    let span = begin..<(n + 1)
    let values = ["1", "1/2", "1/3", "√2/2", "√3/2", "2", "k"]
    var coefficients = values.map { value in
      UIAction(title: value) { [weak self] _ in
        self?.change(tokens, span, value == "1" ? name : "(\(value))*\(name)", i)
      }
    }
    coefficients.append(
      UIAction(title: "自定义系数…") { [weak self] _ in
        guard let self else { return }
        let a = UIAlertController(title: "设置系数", message: nil, preferredStyle: .alert)
        a.addTextField { $0.placeholder = "0.75 或 √3/2" }
        a.addAction(UIAlertAction(title: "取消", style: .cancel))
        a.addAction(
          UIAlertAction(title: "应用", style: .default) { [weak self, weak a] _ in
            guard let self, let raw = a?.textFields?.first?.text else { return }
            guard self.constant(raw)?.isFinite == true else {
              self.invalid()
              return
            }
            self.change(tokens, span, "(\(raw))*\(name)", i)
          })
        self.host?.present(a, animated: true)
      })
    var powerSpan = n..<(n + 1)
    if n + 2 < tokens.count, tokens[n + 1] == "^", Double(tokens[n + 2]) != nil {
      powerSpan = n..<(n + 3)
    }
    if n + 1 < tokens.count, ["²", "³"].contains(tokens[n + 1]) { powerSpan = n..<(n + 2) }
    if n > 0, tokens[n - 1] == "√" { powerSpan = (n - 1)..<(n + 1) }
    let powers = [name, name + "^2", "√" + name].map { text in
      UIAction(title: text) { [weak self] _ in self?.change(tokens, powerSpan, text, i) }
    }
    return UIMenu(
      title: name,
      children: [
        UIMenu(title: "系数", options: .displayInline, children: coefficients),
        UIMenu(title: "幂次", options: .displayInline, children: powers),
        UIAction(title: "自由编辑") { [weak self] _ in self?.onEdit?(i) },
      ])
  }
}
