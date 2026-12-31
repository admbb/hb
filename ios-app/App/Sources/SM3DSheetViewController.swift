import UIKit

/// Native iPad 3D Vector HLR Geometry Lab (m12 `solid3d.rs`).
/// Supports interactive orbit/zoom, polyhedron dynamic unfold, planar cross-sections,
/// circumscribed sphere rendering, exact symbolic metrics, and one-tap TikZ export.
@MainActor
final class SM3DSheetViewController: UIViewController {
  private let execBlock: ([String: Any]) -> [String: Any]?

  private struct SolidKind {
    let id: String
    let label: String
  }

  private let kinds: [SolidKind] = [
    SolidKind(id: "cuboid", label: "立方体"),
    SolidKind(id: "tetrahedron", label: "正四面体"),
    SolidKind(id: "pyramid", label: "四棱锥"),
    SolidKind(id: "prism3", label: "三棱柱"),
    SolidKind(id: "octahedron", label: "正八面体"),
  ]

  private var kind = "cuboid"
  private var yaw: Double = 0.68
  private var pitch: Double = 0.44
  private var zoom: Double = 1.08
  private var unfold: Double = 0.0
  private var section = false
  private var secOffset: Double = 0.0
  private var sphere = false
  private var diagonals = false
  private var ortho = true

  private let canvas = SM3DHLRCanvasView()
  private let kindSeg = UISegmentedControl()
  private let unfoldSlider = UISlider()
  private let unfoldVal = UILabel()
  private let sectionSlider = UISlider()
  private let sectionVal = UILabel()
  private let sectionSwitch = UISwitch()
  private let sphereSwitch = UISwitch()
  private let diagSwitch = UISwitch()
  private let orthoSwitch = UISwitch()
  private let metricsLabel = UILabel()
  private let toastLabel = UILabel()

  init(exec: @escaping ([String: Any]) -> [String: Any]?) {
    self.execBlock = exec
    super.init(nibName: nil, bundle: nil)
    modalPresentationStyle = .formSheet
    preferredContentSize = CGSize(width: 640, height: 680)
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) { fatalError() }

  private var hairlineWidth: CGFloat { 1.0 / max(traitCollection.displayScale, 1.0) }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemGroupedBackground
    buildUI()
    renderScene()
  }

  private func buildUI() {
    // Header
    let header = UIView()
    header.translatesAutoresizingMaskIntoConstraints = false
    let title = UILabel()
    title.text = "3D 矢量消隐与展开"
    title.font = .systemFont(ofSize: 18, weight: .semibold)
    title.textColor = .label
    title.translatesAutoresizingMaskIntoConstraints = false

    let tikzBtn = SFDesignTokens.button(type: .system)
    var tCfg = UIButton.Configuration.tinted()
    tCfg.title = "导出 TikZ"
    tCfg.image = UIImage(systemName: "doc.on.doc")
    tCfg.imagePadding = 5
    tCfg.cornerStyle = .capsule
    tCfg.baseForegroundColor = SFDesignTokens.brandText
    tCfg.contentInsets = NSDirectionalEdgeInsets(top: 5, leading: 10, bottom: 5, trailing: 10)
    tikzBtn.configuration = tCfg
    tikzBtn.accessibilityIdentifier = "solid3d.exportTikz"
    tikzBtn.translatesAutoresizingMaskIntoConstraints = false
    tikzBtn.addAction(UIAction { [weak self] _ in self?.copyTikz() }, for: .touchUpInside)

    let closeBtn = SFDesignTokens.button(type: .close)
    closeBtn.accessibilityLabel = "关闭 3D 实验室"
    closeBtn.translatesAutoresizingMaskIntoConstraints = false
    closeBtn.addAction(UIAction { [weak self] _ in self?.dismiss(animated: true) }, for: .touchUpInside)

    let sep = UIView()
    sep.backgroundColor = UIColor.separator.withAlphaComponent(0.45)
    sep.translatesAutoresizingMaskIntoConstraints = false

    header.addSubview(title)
    header.addSubview(tikzBtn)
    header.addSubview(closeBtn)
    header.addSubview(sep)
    view.addSubview(header)

    // Solid Selector
    for (i, k) in kinds.enumerated() {
      kindSeg.insertSegment(withTitle: k.label, at: i, animated: false)
    }
    kindSeg.selectedSegmentIndex = 0
    kindSeg.translatesAutoresizingMaskIntoConstraints = false
    kindSeg.accessibilityIdentifier = "solid3d.kind"
    kindSeg.addAction(UIAction { [weak self] _ in
      guard let self else { return }
      self.kind = self.kinds[max(0, self.kindSeg.selectedSegmentIndex)].id
      self.renderScene()
    }, for: .valueChanged)
    view.addSubview(kindSeg)

    // Interactive HLR Vector Canvas
    canvas.translatesAutoresizingMaskIntoConstraints = false
    canvas.backgroundColor = .secondarySystemGroupedBackground
    canvas.layer.cornerRadius = 16
    canvas.layer.cornerCurve = .continuous
    canvas.layer.borderWidth = hairlineWidth
    canvas.layer.borderColor = UIColor.separator.withAlphaComponent(0.35).cgColor
    canvas.clipsToBounds = true
    canvas.accessibilityIdentifier = "solid3d.canvas"

    let pan = UIPanGestureRecognizer(target: self, action: #selector(handleOrbit(_:)))
    let pinch = UIPinchGestureRecognizer(target: self, action: #selector(handlePinch(_:)))
    canvas.addGestureRecognizer(pan)
    canvas.addGestureRecognizer(pinch)
    view.addSubview(canvas)

    // Floating Metrics Pill inside bottom of canvas
    metricsLabel.font = .monospacedDigitSystemFont(ofSize: 11.5, weight: .medium)
    metricsLabel.textColor = .label
    metricsLabel.textAlignment = .center
    metricsLabel.numberOfLines = 1
    metricsLabel.adjustsFontSizeToFitWidth = true
    metricsLabel.minimumScaleFactor = 0.72
    metricsLabel.backgroundColor = UIColor.systemBackground.withAlphaComponent(0.84)
    metricsLabel.layer.cornerRadius = 10
    metricsLabel.layer.cornerCurve = .continuous
    metricsLabel.clipsToBounds = true
    metricsLabel.translatesAutoresizingMaskIntoConstraints = false
    canvas.addSubview(metricsLabel)

    toastLabel.font = .systemFont(ofSize: 12, weight: .semibold)
    toastLabel.textColor = .white
    toastLabel.backgroundColor = UIColor(red: 0.06, green: 0.09, blue: 0.16, alpha: 0.88)
    toastLabel.textAlignment = .center
    toastLabel.layer.cornerRadius = 12
    toastLabel.layer.cornerCurve = .continuous
    toastLabel.clipsToBounds = true
    toastLabel.alpha = 0
    toastLabel.translatesAutoresizingMaskIntoConstraints = false
    canvas.addSubview(toastLabel)

    // Controls Card
    let card = UIStackView()
    card.axis = .vertical
    card.spacing = 10
    card.isLayoutMarginsRelativeArrangement = true
    card.layoutMargins = UIEdgeInsets(top: 12, left: 16, bottom: 12, right: 16)
    card.backgroundColor = .secondarySystemGroupedBackground
    card.layer.cornerRadius = 14
    card.layer.cornerCurve = .continuous
    card.layer.borderWidth = hairlineWidth
    card.layer.borderColor = UIColor.separator.withAlphaComponent(0.35).cgColor
    card.translatesAutoresizingMaskIntoConstraints = false

    // Unfold slider row
    unfoldSlider.minimumValue = 0
    unfoldSlider.maximumValue = 1
    unfoldSlider.value = 0
    unfoldSlider.tintColor = SFDesignTokens.brandAccent
    unfoldSlider.accessibilityIdentifier = "solid3d.unfold"
    unfoldVal.text = "0%"
    unfoldVal.font = .monospacedDigitSystemFont(ofSize: 12, weight: .medium)
    unfoldVal.textColor = .secondaryLabel
    unfoldVal.widthAnchor.constraint(equalToConstant: 44).isActive = true
    unfoldVal.textAlignment = .right
    unfoldSlider.addAction(UIAction { [weak self] _ in
      guard let self else { return }
      self.unfold = Double(self.unfoldSlider.value)
      self.unfoldVal.text = String(format: "%.0f%%", self.unfold * 100)
      self.renderScene()
    }, for: .valueChanged)
    card.addArrangedSubview(sliderRow("展开", slider: unfoldSlider, valueLabel: unfoldVal))

    // Section slider row
    sectionSlider.minimumValue = -1.3
    sectionSlider.maximumValue = 1.3
    sectionSlider.value = 0
    sectionSlider.tintColor = SFDesignTokens.brandAccent
    sectionSlider.accessibilityIdentifier = "solid3d.sectionOffset"
    sectionVal.text = "0.00"
    sectionVal.font = .monospacedDigitSystemFont(ofSize: 12, weight: .medium)
    sectionVal.textColor = .secondaryLabel
    sectionVal.widthAnchor.constraint(equalToConstant: 44).isActive = true
    sectionVal.textAlignment = .right
    sectionSlider.addAction(UIAction { [weak self] _ in
      guard let self else { return }
      self.secOffset = Double(self.sectionSlider.value)
      if !self.section {
        self.section = true
        self.sectionSwitch.setOn(true, animated: true)
      }
      self.sectionVal.text = String(format: "%.2f", self.secOffset)
      self.renderScene()
    }, for: .valueChanged)
    card.addArrangedSubview(sliderRow("截面", slider: sectionSlider, valueLabel: sectionVal))

    // Compact Toggle Strip
    let toggles = UIStackView()
    toggles.axis = .horizontal
    toggles.distribution = .fillEqually
    toggles.spacing = 8
    orthoSwitch.isOn = ortho
    sectionSwitch.isOn = section
    sphereSwitch.isOn = sphere
    diagSwitch.isOn = diagonals
    toggles.addArrangedSubview(miniToggle("正交", sw: orthoSwitch) { [weak self] in
      self?.ortho = $0; self?.renderScene()
    })
    toggles.addArrangedSubview(miniToggle("截面", sw: sectionSwitch) { [weak self] in
      self?.section = $0; self?.renderScene()
    })
    toggles.addArrangedSubview(miniToggle("外接球", sw: sphereSwitch) { [weak self] in
      self?.sphere = $0; self?.renderScene()
    })
    toggles.addArrangedSubview(miniToggle("对角线", sw: diagSwitch) { [weak self] in
      self?.diagonals = $0; self?.renderScene()
    })
    card.addArrangedSubview(toggles)
    view.addSubview(card)

    NSLayoutConstraint.activate([
      header.topAnchor.constraint(equalTo: view.topAnchor),
      header.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      header.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      header.heightAnchor.constraint(equalToConstant: 56),
      title.leadingAnchor.constraint(equalTo: header.leadingAnchor, constant: 20),
      title.centerYAnchor.constraint(equalTo: header.centerYAnchor),
      closeBtn.trailingAnchor.constraint(equalTo: header.trailingAnchor, constant: -16),
      closeBtn.centerYAnchor.constraint(equalTo: header.centerYAnchor),
      tikzBtn.trailingAnchor.constraint(equalTo: closeBtn.leadingAnchor, constant: -10),
      tikzBtn.centerYAnchor.constraint(equalTo: header.centerYAnchor),
      sep.leadingAnchor.constraint(equalTo: header.leadingAnchor),
      sep.trailingAnchor.constraint(equalTo: header.trailingAnchor),
      sep.bottomAnchor.constraint(equalTo: header.bottomAnchor),
      sep.heightAnchor.constraint(equalToConstant: hairlineWidth),

      kindSeg.topAnchor.constraint(equalTo: header.bottomAnchor, constant: 12),
      kindSeg.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
      kindSeg.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),

      canvas.topAnchor.constraint(equalTo: kindSeg.bottomAnchor, constant: 12),
      canvas.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
      canvas.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),
      canvas.bottomAnchor.constraint(equalTo: card.topAnchor, constant: -12),

      metricsLabel.leadingAnchor.constraint(greaterThanOrEqualTo: canvas.leadingAnchor, constant: 12),
      metricsLabel.trailingAnchor.constraint(lessThanOrEqualTo: canvas.trailingAnchor, constant: -12),
      metricsLabel.centerXAnchor.constraint(equalTo: canvas.centerXAnchor),
      metricsLabel.bottomAnchor.constraint(equalTo: canvas.bottomAnchor, constant: -10),
      metricsLabel.heightAnchor.constraint(equalToConstant: 24),

      toastLabel.centerXAnchor.constraint(equalTo: canvas.centerXAnchor),
      toastLabel.topAnchor.constraint(equalTo: canvas.topAnchor, constant: 12),
      toastLabel.heightAnchor.constraint(equalToConstant: 28),
      toastLabel.widthAnchor.constraint(greaterThanOrEqualToConstant: 140),

      card.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
      card.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),
      card.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -12),
    ])
  }

  private func sliderRow(_ title: String, slider: UISlider, valueLabel: UILabel) -> UIView {
    let row = UIStackView()
    row.axis = .horizontal
    row.alignment = .center
    row.spacing = 10
    let lbl = UILabel()
    lbl.text = title
    lbl.font = .systemFont(ofSize: 13, weight: .medium)
    lbl.textColor = .label
    lbl.widthAnchor.constraint(equalToConstant: 36).isActive = true
    row.addArrangedSubview(lbl)
    row.addArrangedSubview(slider)
    row.addArrangedSubview(valueLabel)
    return row
  }

  private func miniToggle(_ title: String, sw: UISwitch, onChange: @escaping (Bool) -> Void) -> UIView {
    let s = UIStackView()
    s.axis = .vertical
    s.alignment = .center
    s.spacing = 4
    sw.onTintColor = SFDesignTokens.brandAccent
    sw.transform = CGAffineTransform(scaleX: 0.82, y: 0.82)
    sw.addAction(UIAction { [weak sw] _ in
      guard let sw else { return }
      onChange(sw.isOn)
    }, for: .valueChanged)
    let lbl = UILabel()
    lbl.text = title
    lbl.font = .systemFont(ofSize: 11.5, weight: .medium)
    lbl.textColor = .secondaryLabel
    s.addArrangedSubview(sw)
    s.addArrangedSubview(lbl)
    return s
  }

  private func configJSON() -> String {
    let dict: [String: Any] = [
      "kind": kind,
      "yaw": yaw,
      "pitch": pitch,
      "zoom": zoom,
      "unfold": unfold,
      "section": section,
      "secOffset": secOffset,
      "sphere": sphere,
      "diagonals": diagonals,
      "ortho": ortho,
      "showNetCuts": true,
    ]
    guard let data = try? JSONSerialization.data(withJSONObject: dict),
      let str = String(data: data, encoding: .utf8)
    else { return "{}" }
    return str
  }

  private func renderScene() {
    guard let res = execBlock(["action": "render_3d", "cfg": configJSON()]),
      let raw = res["result"] as? String,
      let data = raw.data(using: .utf8),
      let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    else { return }
    canvas.scene = obj
    canvas.setNeedsDisplay()
    if let m = obj["metrics"] as? [String: Any] {
      let vol = m["volume"] as? String ?? ""
      let area = m["surfaceArea"] as? String ?? ""
      let sr = m["sphereR"] as? String ?? ""
      let secA = m["sectionArea"] as? String ?? ""
      let sides = m["sectionSides"] as? Int ?? 0
      var parts: [String] = []
      if !vol.isEmpty { parts.append("V = \(vol)") }
      if !area.isEmpty { parts.append("S = \(area)") }
      if sphere && !sr.isEmpty { parts.append("R = \(sr)") }
      if section && sides > 0 && !secA.isEmpty { parts.append("\(sides)边形截面 S = \(secA)") }
      metricsLabel.text = "  " + parts.joined(separator: "   ·   ") + "  "
    }
  }

  private func copyTikz() {
    guard let res = execBlock(["action": "export_3d_tikz", "cfg": configJSON()]),
      let tikz = res["tikz"] as? String, !tikz.isEmpty
    else { return }
    UIPasteboard.general.string = tikz
    toastLabel.text = "  已复制 TikZ 代码  "
    UIView.animate(withDuration: 0.18) { self.toastLabel.alpha = 1 }
    DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) {
      UIView.animate(withDuration: 0.25) { self.toastLabel.alpha = 0 }
    }
  }

  @objc private func handleOrbit(_ g: UIPanGestureRecognizer) {
    let t = g.translation(in: canvas)
    g.setTranslation(.zero, in: canvas)
    yaw += Double(t.x) * 0.0085
    pitch = max(-1.5, min(1.5, pitch + Double(t.y) * 0.0085))
    renderScene()
  }

  @objc private func handlePinch(_ g: UIPinchGestureRecognizer) {
    guard g.state == .changed else { return }
    zoom = max(0.45, min(2.8, zoom * Double(g.scale)))
    g.scale = 1
    renderScene()
  }

  override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
    super.traitCollectionDidChange(previousTraitCollection)
    canvas.setNeedsDisplay()
  }
}

/// CoreGraphics painter-order HLR vector canvas consuming `render_3d` JSON directly.
private final class SM3DHLRCanvasView: UIView {
  var scene: [String: Any]?

  override func draw(_ rect: CGRect) {
    guard let ctx = UIGraphicsGetCurrentContext(), let scene else { return }
    let isDark = traitCollection.userInterfaceStyle == .dark
    let scale = min(rect.width, rect.height) * 0.19
    let cx = rect.midX
    let cy = rect.midY - 8
    let map: (Double, Double) -> CGPoint = { x, y in
      CGPoint(x: cx + CGFloat(x) * scale, y: cy - CGFloat(y) * scale)
    }

    // Sphere silhouette & equator arcs
    if let sp = scene["sphere"] as? [String: Any],
      let scx = sp["cx"] as? Double, let scy = sp["cy"] as? Double, let sr = sp["r"] as? Double
    {
      let center = map(scx, scy)
      let rad = CGFloat(sr) * scale
      let accent = SFDesignTokens.brandAccent.resolvedColor(with: traitCollection)
      ctx.setFillColor(accent.withAlphaComponent(isDark ? 0.07 : 0.05).cgColor)
      ctx.fillEllipse(in: CGRect(x: center.x - rad, y: center.y - rad, width: rad * 2, height: rad * 2))
      ctx.setStrokeColor(accent.withAlphaComponent(0.55).cgColor)
      ctx.setLineWidth(1.1)
      ctx.strokeEllipse(in: CGRect(x: center.x - rad, y: center.y - rad, width: rad * 2, height: rad * 2))
      drawPolyline(ctx, sp["eqDashed"], map: map, color: accent.withAlphaComponent(0.35), width: 0.9, dashed: true)
      drawPolyline(ctx, sp["eqSolid"], map: map, color: accent.withAlphaComponent(0.65), width: 1.0, dashed: false)
    }

    // Faces (painter shaded)
    if let faces = scene["faces"] as? [[String: Any]] {
      for f in faces {
        guard let pts = f["pts"] as? [[Double]], pts.count >= 3 else { continue }
        let lum = CGFloat(f["lum"] as? Double ?? 0.5)
        let kind = f["kind"] as? String ?? ""
        ctx.beginPath()
        ctx.move(to: map(pts[0][0], pts[0][1]))
        for p in pts.dropFirst() {
          if p.count >= 2 { ctx.addLine(to: map(p[0], p[1])) }
        }
        ctx.closePath()
        if kind == "section" {
          ctx.setFillColor(UIColor(red: 0.96, green: 0.45, blue: 0.07, alpha: isDark ? 0.30 : 0.22).cgColor)
        } else if isDark {
          let v = 0.16 + lum * 0.22
          ctx.setFillColor(UIColor(red: v * 0.92, green: v * 0.98, blue: v * 1.15, alpha: 0.78).cgColor)
        } else {
          let v = 0.74 + lum * 0.22
          ctx.setFillColor(UIColor(red: v * 0.92, green: v * 0.96, blue: v, alpha: 0.80).cgColor)
        }
        ctx.fillPath()
      }
    }

    // HLR Segments (dashed hidden + solid visible)
    let solidColor = isDark ? UIColor(white: 0.92, alpha: 0.95) : UIColor(red: 0.08, green: 0.12, blue: 0.22, alpha: 0.92)
    let hiddenColor = isDark ? UIColor(white: 0.65, alpha: 0.48) : UIColor(red: 0.25, green: 0.32, blue: 0.45, alpha: 0.42)
    let secColor = UIColor(red: 0.92, green: 0.38, blue: 0.04, alpha: 1.0)
    let diagColor = SFDesignTokens.brandAccent.resolvedColor(with: traitCollection)

    if let segs = scene["segments"] as? [[String: Any]] {
      for s in segs {
        guard let x1 = s["x1"] as? Double, let y1 = s["y1"] as? Double,
          let x2 = s["x2"] as? Double, let y2 = s["y2"] as? Double
        else { continue }
        let hidden = s["hidden"] as? Bool ?? false
        let skind = s["kind"] as? String ?? ""
        ctx.beginPath()
        ctx.move(to: map(x1, y1))
        ctx.addLine(to: map(x2, y2))
        if skind == "section" {
          ctx.setStrokeColor(secColor.cgColor)
          ctx.setLineWidth(hidden ? 1.15 : 1.9)
        } else if skind == "diagonal" {
          ctx.setStrokeColor(diagColor.withAlphaComponent(hidden ? 0.55 : 0.9).cgColor)
          ctx.setLineWidth(hidden ? 1.0 : 1.45)
        } else {
          ctx.setStrokeColor((hidden ? hiddenColor : solidColor).cgColor)
          ctx.setLineWidth(hidden ? 1.0 : 1.6)
        }
        ctx.setLineCap(.round)
        ctx.setLineDash(phase: 0, lengths: hidden ? [5, 4] : [])
        ctx.strokePath()
      }
      ctx.setLineDash(phase: 0, lengths: [])
    }

    // Vertex dots + labels
    if let verts = scene["vertices"] as? [[String: Any]] {
      for v in verts {
        guard let x = v["x"] as? Double, let y = v["y"] as? Double else { continue }
        let pt = map(x, y)
        let hidden = v["hidden"] as? Bool ?? false
        ctx.setFillColor((hidden ? hiddenColor : solidColor).cgColor)
        ctx.fillEllipse(in: CGRect(x: pt.x - 2.4, y: pt.y - 2.4, width: 4.8, height: 4.8))
        if let label = v["label"] as? String, !label.isEmpty {
          let attrs: [NSAttributedString.Key: Any] = [
            .font: UIFont.systemFont(ofSize: 12, weight: .semibold),
            .foregroundColor: hidden ? hiddenColor : solidColor,
          ]
          (label as NSString).draw(at: CGPoint(x: pt.x + 5, y: pt.y - 14), withAttributes: attrs)
        }
      }
    }
  }

  private func drawPolyline(
    _ ctx: CGContext,
    _ raw: Any?,
    map: (Double, Double) -> CGPoint,
    color: UIColor,
    width: CGFloat,
    dashed: Bool
  ) {
    guard let pts = raw as? [[Double]], pts.count >= 2 else { return }
    ctx.beginPath()
    ctx.move(to: map(pts[0][0], pts[0][1]))
    for p in pts.dropFirst() {
      if p.count >= 2 { ctx.addLine(to: map(p[0], p[1])) }
    }
    ctx.setStrokeColor(color.cgColor)
    ctx.setLineWidth(width)
    ctx.setLineDash(phase: 0, lengths: dashed ? [4, 4] : [])
    ctx.strokePath()
    ctx.setLineDash(phase: 0, lengths: [])
  }
}
