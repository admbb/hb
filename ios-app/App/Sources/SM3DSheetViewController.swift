import UIKit

/// Complete native iPad 3D Vector HLR Geometry Lab exposing 100% of `smapimath-core::solid3d`.
/// Includes all 10 solids (polyhedra + cylinder/cone/sphere/revolution), dynamic unfold nets /
/// revolution profiles, custom dimensions (dimA/B/C), section plane normals & offset,
/// circumscribed sphere, diagonals, cut lines, orthographic triad (threeView), printMono mode,
/// camera presets, exact symbolic metrics, and TikZ copy/share export.
@MainActor
final class SM3DSheetViewController: UIViewController {
  private let execBlock: ([String: Any]) -> [String: Any]?
  var embedded = false

  private struct SolidKind {
    let id: String
    let label: String
    let dimLabels: [(String, Double, Double, Double)] // (name, default, min, max)
  }

  private let kinds: [SolidKind] = [
    SolidKind(id: "cube", label: "正方体", dimLabels: [("棱长 a", 2.0, 0.8, 5.0)]),
    SolidKind(id: "cuboid", label: "长方体", dimLabels: [("长 a", 2.4, 0.8, 6.0), ("宽 b", 1.8, 0.8, 6.0), ("高 c", 1.6, 0.8, 6.0)]),
    SolidKind(id: "tetrahedron", label: "正四面体", dimLabels: [("棱长 a", 2.4, 0.8, 5.0)]),
    SolidKind(id: "pyramid", label: "四棱锥", dimLabels: [("底边 a", 2.2, 0.8, 5.0), ("高 h", 2.0, 0.8, 5.0)]),
    SolidKind(id: "prism3", label: "三棱柱", dimLabels: [("底边 a", 2.0, 0.8, 5.0), ("高 h", 2.1, 0.8, 5.0)]),
    SolidKind(id: "octahedron", label: "正八面体", dimLabels: [("棱长 a", 2.05, 0.8, 5.0)]),
    SolidKind(id: "cylinder", label: "圆柱", dimLabels: [("半径 r", 1.0, 0.4, 3.0), ("高 h", 2.2, 0.8, 5.0)]),
    SolidKind(id: "cone", label: "圆锥", dimLabels: [("半径 r", 1.1, 0.4, 3.0), ("高 h", 2.3, 0.8, 5.0)]),
    SolidKind(id: "sphere", label: "球体", dimLabels: [("半径 r", 1.6, 0.5, 3.0)]),
    SolidKind(id: "revolution", label: "旋转体", dimLabels: [("高 h", 2.2, 0.8, 5.0), ("下底 r₁", 1.2, 0.3, 3.0), ("上底 r₂", 0.55, 0.2, 2.5)]),
  ]

  private let normalPresets: [(String, Double, Double, Double)] = [
    ("斜切", 1, 1, 1),
    ("水平", 0, 0, 1),
    ("正切", 0, 1, 0),
    ("侧切", 1, 0, 0),
    ("对角", 1, 1, 0),
  ]

  private var kind = "cube"
  private var yaw: Double = 0.68
  private var pitch: Double = 0.44
  private var zoom: Double = 1.08
  private var unfold: Double = 0.0
  private var net: Int = 0
  private var section = false
  private var secNx: Double = 1
  private var secNy: Double = 1
  private var secNz: Double = 1
  private var secOffset: Double = 0.0
  private var sphere = false
  private var diagonals = false
  private var ortho = true
  private var showNetCuts = true
  private var threeView = false
  private var printMono = false
  private var dimA: Double = 2.0
  private var dimB: Double = 1.8
  private var dimC: Double = 1.6
  private var netNames: [String] = []

  private let canvas = SM3DHLRCanvasView()
  private let kindStack = UIStackView()
  private var kindButtons: [String: UIButton] = [:]
  private let netBtn = SFDesignTokens.button(type: .system)
  private let normalBtn = SFDesignTokens.button(type: .system)
  private let unfoldLabel = UILabel()
  private let unfoldSlider = UISlider()
  private let unfoldVal = UILabel()
  private let sectionSlider = UISlider()
  private let sectionVal = UILabel()
  private let dimsStack = UIStackView()
  private let metricsLabel = UILabel()
  private let toastLabel = UILabel()
  private let sectionSwitch = UISwitch()
  private let sphereSwitch = UISwitch()
  private let diagSwitch = UISwitch()
  private let orthoSwitch = UISwitch()
  private let cutSwitch = UISwitch()
  private let threeViewSwitch = UISwitch()
  private let monoSwitch = UISwitch()

  init(exec: @escaping ([String: Any]) -> [String: Any]?) {
    self.execBlock = exec
    super.init(nibName: nil, bundle: nil)
    modalPresentationStyle = .pageSheet
    preferredContentSize = CGSize(width: 720, height: 760)
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) { fatalError() }

  private var hairlineWidth: CGFloat { 1.0 / max(traitCollection.displayScale, 1.0) }
  private var currentKindSpec: SolidKind { kinds.first { $0.id == kind } ?? kinds[0] }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemGroupedBackground
    buildUI()
    applyDefaultDims(for: currentKindSpec)
    rebuildDimSliders()
    renderScene()
  }

  private func buildUI() {
    // Header
    let header = UIView()
    header.translatesAutoresizingMaskIntoConstraints = false
    let title = UILabel()
    title.text = "3D 矢量消隐 · 展开 · 截面 · 旋转体"
    title.font = .systemFont(ofSize: 17, weight: .semibold)
    title.textColor = .label
    title.translatesAutoresizingMaskIntoConstraints = false

    let shareBtn = SFDesignTokens.button(type: .system)
    var shCfg = UIButton.Configuration.tinted()
    shCfg.title = "TikZ"
    shCfg.image = UIImage(systemName: "doc.on.doc")
    shCfg.imagePadding = 4
    shCfg.cornerStyle = .capsule
    shCfg.baseForegroundColor = SFDesignTokens.brandText
    shCfg.contentInsets = NSDirectionalEdgeInsets(top: 5, leading: 10, bottom: 5, trailing: 10)
    shareBtn.configuration = shCfg
    shareBtn.accessibilityIdentifier = "solid3d.exportTikz"
    shareBtn.translatesAutoresizingMaskIntoConstraints = false
    shareBtn.showsMenuAsPrimaryAction = true
    shareBtn.menu = UIMenu(children: [
      UIAction(title: "复制 TikZ 代码", image: UIImage(systemName: "doc.on.doc")) { [weak self] _ in self?.copyTikz() },
      UIAction(title: "分享 / 保存 TikZ", image: UIImage(systemName: "square.and.arrow.up")) { [weak self] _ in self?.shareTikz() },
    ])

    let closeBtn = SFDesignTokens.button(type: .close)
    closeBtn.isHidden = embedded
    closeBtn.accessibilityLabel = "关闭 3D 实验室"
    closeBtn.translatesAutoresizingMaskIntoConstraints = false
    closeBtn.addAction(UIAction { [weak self] _ in self?.dismiss(animated: true) }, for: .touchUpInside)

    let sep = UIView()
    sep.backgroundColor = UIColor.separator.withAlphaComponent(0.45)
    sep.translatesAutoresizingMaskIntoConstraints = false

    header.addSubview(title)
    header.addSubview(shareBtn)
    header.addSubview(closeBtn)
    header.addSubview(sep)
    view.addSubview(header)

    // Scrollable 10-Solid Selector Strip
    let kindScroll = UIScrollView()
    kindScroll.showsHorizontalScrollIndicator = false
    kindScroll.translatesAutoresizingMaskIntoConstraints = false
    kindStack.axis = .horizontal
    kindStack.spacing = 6
    kindStack.translatesAutoresizingMaskIntoConstraints = false
    kindScroll.addSubview(kindStack)
    NSLayoutConstraint.activate([
      kindStack.topAnchor.constraint(equalTo: kindScroll.contentLayoutGuide.topAnchor),
      kindStack.bottomAnchor.constraint(equalTo: kindScroll.contentLayoutGuide.bottomAnchor),
      kindStack.leadingAnchor.constraint(equalTo: kindScroll.contentLayoutGuide.leadingAnchor),
      kindStack.trailingAnchor.constraint(equalTo: kindScroll.contentLayoutGuide.trailingAnchor),
      kindStack.heightAnchor.constraint(equalToConstant: 32),
    ])
    for k in kinds {
      let b = SFDesignTokens.button(configuration: .plain(), primaryAction: UIAction { [weak self] _ in
        guard let self else { return }
        self.kind = k.id
        self.net = 0
        self.unfold = k.id == "revolution" ? 1.0 : 0.0
        self.unfoldSlider.value = Float(self.unfold)
        self.applyDefaultDims(for: k)
        self.updateKindButtons()
        self.rebuildDimSliders()
        self.renderScene()
      })
      b.layer.cornerCurve = .continuous
      kindButtons[k.id] = b
      kindStack.addArrangedSubview(b)
    }
    updateKindButtons()
    view.addSubview(kindScroll)

    // Interactive HLR Canvas
    canvas.translatesAutoresizingMaskIntoConstraints = false
    canvas.backgroundColor = .secondarySystemGroupedBackground
    canvas.layer.cornerRadius = 16
    canvas.layer.cornerCurve = .continuous
    canvas.layer.borderWidth = hairlineWidth
    canvas.layer.borderColor = UIColor.separator.withAlphaComponent(0.35).cgColor
    canvas.clipsToBounds = true
    canvas.accessibilityIdentifier = "solid3d.canvas"
    canvas.addGestureRecognizer(UIPanGestureRecognizer(target: self, action: #selector(handleOrbit(_:))))
    canvas.addGestureRecognizer(UIPinchGestureRecognizer(target: self, action: #selector(handlePinch(_:))))
    view.addSubview(canvas)

    // Camera Presets Floating Top-Left inside canvas
    let camStrip = UIStackView()
    camStrip.axis = .horizontal
    camStrip.spacing = 4
    camStrip.translatesAutoresizingMaskIntoConstraints = false
    for (lbl, yv, pv) in [("等轴", 0.68, 0.44), ("主视", 0.0, 0.0), ("俯视", 0.0, 1.54), ("左视", -Double.pi / 2, 0.0)] {
      var c = UIButton.Configuration.filled()
      c.title = lbl
      c.baseBackgroundColor = UIColor.systemBackground.withAlphaComponent(0.78)
      c.baseForegroundColor = .label
      c.cornerStyle = .capsule
      c.contentInsets = NSDirectionalEdgeInsets(top: 3, leading: 8, bottom: 3, trailing: 8)
      c.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
        var o = $0; o.font = .systemFont(ofSize: 11, weight: .medium); return o
      }
      let b = SFDesignTokens.button(configuration: c, primaryAction: UIAction { [weak self] _ in
        guard let self else { return }
        self.yaw = yv; self.pitch = pv; self.zoom = 1.08
        self.renderScene()
      })
      camStrip.addArrangedSubview(b)
    }
    canvas.addSubview(camStrip)

    metricsLabel.font = .monospacedDigitSystemFont(ofSize: 11.5, weight: .medium)
    metricsLabel.textColor = .label
    metricsLabel.textAlignment = .center
    metricsLabel.adjustsFontSizeToFitWidth = true
    metricsLabel.minimumScaleFactor = 0.7
    metricsLabel.backgroundColor = UIColor.systemBackground.withAlphaComponent(0.84)
    metricsLabel.layer.cornerRadius = 10
    metricsLabel.layer.cornerCurve = .continuous
    metricsLabel.clipsToBounds = true
    metricsLabel.translatesAutoresizingMaskIntoConstraints = false
    canvas.addSubview(metricsLabel)

    toastLabel.font = .systemFont(ofSize: 12, weight: .semibold)
    toastLabel.textColor = .white
    toastLabel.backgroundColor = UIColor(red: 0.06, green: 0.09, blue: 0.16, alpha: 0.90)
    toastLabel.textAlignment = .center
    toastLabel.layer.cornerRadius = 12
    toastLabel.layer.cornerCurve = .continuous
    toastLabel.clipsToBounds = true
    toastLabel.alpha = 0
    toastLabel.translatesAutoresizingMaskIntoConstraints = false
    canvas.addSubview(toastLabel)

    // Scrollable Control Sheet below canvas
    let ctrlScroll = UIScrollView()
    ctrlScroll.translatesAutoresizingMaskIntoConstraints = false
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
    ctrlScroll.addSubview(card)
    NSLayoutConstraint.activate([
      card.topAnchor.constraint(equalTo: ctrlScroll.contentLayoutGuide.topAnchor),
      card.bottomAnchor.constraint(equalTo: ctrlScroll.contentLayoutGuide.bottomAnchor),
      card.leadingAnchor.constraint(equalTo: ctrlScroll.frameLayoutGuide.leadingAnchor),
      card.trailingAnchor.constraint(equalTo: ctrlScroll.frameLayoutGuide.trailingAnchor),
    ])

    // Net / Profile & Section Normal Menu Row
    let menuRow = UIStackView()
    menuRow.axis = .horizontal
    menuRow.spacing = 10
    menuRow.distribution = .fillEqually
    netBtn.showsMenuAsPrimaryAction = true
    netBtn.accessibilityIdentifier = "solid3d.net"
    normalBtn.showsMenuAsPrimaryAction = true
    normalBtn.accessibilityIdentifier = "solid3d.normal"
    updateNormalMenu()
    menuRow.addArrangedSubview(netBtn)
    menuRow.addArrangedSubview(normalBtn)
    card.addArrangedSubview(menuRow)

    // Unfold / Revolution Sweep Slider
    unfoldSlider.minimumValue = 0
    unfoldSlider.maximumValue = 1
    unfoldSlider.value = Float(unfold)
    unfoldSlider.tintColor = SFDesignTokens.brandAccent
    unfoldSlider.accessibilityIdentifier = "solid3d.unfold"
    unfoldLabel.font = .systemFont(ofSize: 12.5, weight: .medium)
    unfoldLabel.widthAnchor.constraint(equalToConstant: 46).isActive = true
    unfoldVal.font = .monospacedDigitSystemFont(ofSize: 12, weight: .medium)
    unfoldVal.textColor = .secondaryLabel
    unfoldVal.widthAnchor.constraint(equalToConstant: 48).isActive = true
    unfoldVal.textAlignment = .right
    unfoldSlider.addAction(UIAction { [weak self] _ in
      guard let self else { return }
      self.unfold = Double(self.unfoldSlider.value)
      self.renderScene()
    }, for: .valueChanged)
    let unfoldRow = UIStackView(arrangedSubviews: [unfoldLabel, unfoldSlider, unfoldVal])
    unfoldRow.alignment = .center
    unfoldRow.spacing = 8
    card.addArrangedSubview(unfoldRow)

    // Section Plane Offset
    sectionSlider.minimumValue = -1.6
    sectionSlider.maximumValue = 1.6
    sectionSlider.value = 0
    sectionSlider.tintColor = SFDesignTokens.brandAccent
    sectionVal.text = "0.00"
    sectionVal.font = .monospacedDigitSystemFont(ofSize: 12, weight: .medium)
    sectionVal.textColor = .secondaryLabel
    sectionVal.widthAnchor.constraint(equalToConstant: 48).isActive = true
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
    let secLbl = UILabel()
    secLbl.text = "截面距"
    secLbl.font = .systemFont(ofSize: 12.5, weight: .medium)
    secLbl.widthAnchor.constraint(equalToConstant: 46).isActive = true
    let secRow = UIStackView(arrangedSubviews: [secLbl, sectionSlider, sectionVal])
    secRow.alignment = .center
    secRow.spacing = 8
    card.addArrangedSubview(secRow)

    // Dynamic Custom Dimension Sliders (dimA / dimB / dimC)
    dimsStack.axis = .vertical
    dimsStack.spacing = 6
    card.addArrangedSubview(dimsStack)

    // Full Toggle Grid (7 kernel flags)
    let row1 = UIStackView()
    row1.distribution = .fillEqually
    orthoSwitch.isOn = ortho
    sectionSwitch.isOn = section
    sphereSwitch.isOn = sphere
    diagSwitch.isOn = diagonals
    row1.addArrangedSubview(miniToggle("正交", sw: orthoSwitch) { [weak self] in self?.ortho = $0; self?.renderScene() })
    row1.addArrangedSubview(miniToggle("截面", sw: sectionSwitch) { [weak self] in self?.section = $0; self?.renderScene() })
    row1.addArrangedSubview(miniToggle("外接球", sw: sphereSwitch) { [weak self] in self?.sphere = $0; self?.renderScene() })
    row1.addArrangedSubview(miniToggle("对角线", sw: diagSwitch) { [weak self] in self?.diagonals = $0; self?.renderScene() })
    card.addArrangedSubview(row1)

    let row2 = UIStackView()
    row2.distribution = .fillEqually
    cutSwitch.isOn = showNetCuts
    threeViewSwitch.isOn = threeView
    monoSwitch.isOn = printMono
    row2.addArrangedSubview(miniToggle("裁切线", sw: cutSwitch) { [weak self] in self?.showNetCuts = $0; self?.renderScene() })
    row2.addArrangedSubview(miniToggle("三视图", sw: threeViewSwitch) { [weak self] in self?.threeView = $0; self?.renderScene() })
    row2.addArrangedSubview(miniToggle("黑白印刷", sw: monoSwitch) { [weak self] in self?.printMono = $0; self?.renderScene() })
    row2.addArrangedSubview(UIView())
    card.addArrangedSubview(row2)

    view.addSubview(ctrlScroll)

    NSLayoutConstraint.activate([
      header.topAnchor.constraint(equalTo: embedded ? view.safeAreaLayoutGuide.topAnchor : view.topAnchor, constant: embedded ? 4 : 0),
      header.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      header.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      header.heightAnchor.constraint(equalToConstant: embedded ? 44 : 54),
      title.leadingAnchor.constraint(equalTo: header.leadingAnchor, constant: 20),
      title.centerYAnchor.constraint(equalTo: header.centerYAnchor),
      closeBtn.trailingAnchor.constraint(equalTo: header.trailingAnchor, constant: -16),
      closeBtn.centerYAnchor.constraint(equalTo: header.centerYAnchor),
      shareBtn.trailingAnchor.constraint(equalTo: closeBtn.leadingAnchor, constant: -10),
      shareBtn.centerYAnchor.constraint(equalTo: header.centerYAnchor),
      sep.leadingAnchor.constraint(equalTo: header.leadingAnchor),
      sep.trailingAnchor.constraint(equalTo: header.trailingAnchor),
      sep.bottomAnchor.constraint(equalTo: header.bottomAnchor),
      sep.heightAnchor.constraint(equalToConstant: hairlineWidth),

      kindScroll.topAnchor.constraint(equalTo: header.bottomAnchor, constant: 10),
      kindScroll.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
      kindScroll.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),
      kindScroll.heightAnchor.constraint(equalToConstant: 32),

      canvas.topAnchor.constraint(equalTo: kindScroll.bottomAnchor, constant: 10),
      canvas.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
      canvas.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),
      canvas.heightAnchor.constraint(equalTo: view.heightAnchor, multiplier: 0.44),

      camStrip.topAnchor.constraint(equalTo: canvas.topAnchor, constant: 10),
      camStrip.leadingAnchor.constraint(equalTo: canvas.leadingAnchor, constant: 10),

      metricsLabel.leadingAnchor.constraint(greaterThanOrEqualTo: canvas.leadingAnchor, constant: 12),
      metricsLabel.trailingAnchor.constraint(lessThanOrEqualTo: canvas.trailingAnchor, constant: -12),
      metricsLabel.centerXAnchor.constraint(equalTo: canvas.centerXAnchor),
      metricsLabel.bottomAnchor.constraint(equalTo: canvas.bottomAnchor, constant: -10),
      metricsLabel.heightAnchor.constraint(equalToConstant: 24),

      toastLabel.centerXAnchor.constraint(equalTo: canvas.centerXAnchor),
      toastLabel.topAnchor.constraint(equalTo: canvas.topAnchor, constant: 12),
      toastLabel.heightAnchor.constraint(equalToConstant: 28),
      toastLabel.widthAnchor.constraint(greaterThanOrEqualToConstant: 140),

      ctrlScroll.topAnchor.constraint(equalTo: canvas.bottomAnchor, constant: 10),
      ctrlScroll.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
      ctrlScroll.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),
      ctrlScroll.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -10),
    ])
  }

  private func applyDefaultDims(for spec: SolidKind) {
    if spec.dimLabels.count >= 1 { dimA = spec.dimLabels[0].1 }
    if spec.dimLabels.count >= 2 { dimB = spec.dimLabels[1].1 }
    if spec.dimLabels.count >= 3 { dimC = spec.dimLabels[2].1 }
  }

  private func rebuildDimSliders() {
    dimsStack.arrangedSubviews.forEach { $0.removeFromSuperview() }
    let specs = currentKindSpec.dimLabels
    for (idx, item) in specs.enumerated() {
      let sl = UISlider()
      sl.minimumValue = Float(item.2)
      sl.maximumValue = Float(item.3)
      let cur = idx == 0 ? dimA : (idx == 1 ? dimB : dimC)
      sl.value = Float(cur)
      sl.tintColor = SFDesignTokens.brandAccent
      let val = UILabel()
      val.text = String(format: "%.2f", cur)
      val.font = .monospacedDigitSystemFont(ofSize: 12, weight: .medium)
      val.textColor = .secondaryLabel
      val.widthAnchor.constraint(equalToConstant: 48).isActive = true
      val.textAlignment = .right
      let lbl = UILabel()
      lbl.text = item.0
      lbl.font = .systemFont(ofSize: 12, weight: .medium)
      lbl.widthAnchor.constraint(equalToConstant: 46).isActive = true
      sl.addAction(UIAction { [weak self, weak sl, weak val] _ in
        guard let self, let sl, let val else { return }
        let v = Double(sl.value)
        if idx == 0 { self.dimA = v }
        else if idx == 1 { self.dimB = v }
        else { self.dimC = v }
        val.text = String(format: "%.2f", v)
        self.renderScene()
      }, for: .valueChanged)
      let row = UIStackView(arrangedSubviews: [lbl, sl, val])
      row.alignment = .center
      row.spacing = 8
      dimsStack.addArrangedSubview(row)
    }
  }

  private func updateKindButtons() {
    let accent = SFDesignTokens.brandAccent.resolvedColor(with: traitCollection)
    for k in kinds {
      guard let b = kindButtons[k.id] else { continue }
      let on = (k.id == kind)
      var cfg = UIButton.Configuration.plain()
      cfg.title = k.label
      cfg.baseForegroundColor = on ? .white : .label
      cfg.background.backgroundColor = on ? SFDesignTokens.primaryFill : accent.withAlphaComponent(0.08)
      cfg.background.cornerRadius = 16
      cfg.contentInsets = NSDirectionalEdgeInsets(top: 5, leading: 12, bottom: 5, trailing: 12)
      cfg.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
        var o = $0; o.font = .systemFont(ofSize: 12.5, weight: on ? .semibold : .medium); return o
      }
      b.configuration = cfg
    }
  }

  private func updateNetMenu() {
    let prefix = kind == "revolution" ? "母线" : "展开图"
    let activeTitle = netNames.indices.contains(net) ? netNames[net] : (netNames.first ?? "默认")
    var cfg = UIButton.Configuration.tinted()
    cfg.title = "\(prefix)：\(activeTitle)"
    cfg.baseForegroundColor = SFDesignTokens.brandText
    cfg.cornerStyle = .medium
    cfg.contentInsets = NSDirectionalEdgeInsets(top: 6, leading: 10, bottom: 6, trailing: 10)
    netBtn.configuration = cfg
    netBtn.isEnabled = netNames.count > 1
    netBtn.menu = UIMenu(children: netNames.enumerated().map { idx, nm in
      UIAction(title: nm, state: idx == net ? .on : .off) { [weak self] _ in
        guard let self else { return }
        self.net = idx
        self.updateNetMenu()
        self.renderScene()
      }
    })
  }

  private func updateNormalMenu() {
    let label = normalPresets.first { abs($0.1 - secNx) < 0.01 && abs($0.2 - secNy) < 0.01 && abs($0.3 - secNz) < 0.01 }?.0 ?? "自定义"
    var cfg = UIButton.Configuration.tinted()
    cfg.title = "法向量：\(label)"
    cfg.baseForegroundColor = .label
    cfg.cornerStyle = .medium
    cfg.contentInsets = NSDirectionalEdgeInsets(top: 6, leading: 10, bottom: 6, trailing: 10)
    normalBtn.configuration = cfg
    normalBtn.menu = UIMenu(children: normalPresets.map { p in
      let on = abs(p.1 - secNx) < 0.01 && abs(p.2 - secNy) < 0.01 && abs(p.3 - secNz) < 0.01
      return UIAction(title: "\(p.0) (\(Int(p.1)),\(Int(p.2)),\(Int(p.3)))", state: on ? .on : .off) { [weak self] _ in
        guard let self else { return }
        self.secNx = p.1; self.secNy = p.2; self.secNz = p.3
        if !self.section { self.section = true; self.sectionSwitch.setOn(true, animated: true) }
        self.updateNormalMenu()
        self.renderScene()
      }
    })
  }

  private func miniToggle(_ title: String, sw: UISwitch, onChange: @escaping (Bool) -> Void) -> UIView {
    let s = UIStackView()
    s.axis = .vertical
    s.alignment = .center
    s.spacing = 2
    sw.onTintColor = SFDesignTokens.brandAccent
    sw.transform = CGAffineTransform(scaleX: 0.78, y: 0.78)
    sw.addAction(UIAction { [weak sw] _ in
      guard let sw else { return }
      onChange(sw.isOn)
    }, for: .valueChanged)
    let lbl = UILabel()
    lbl.text = title
    lbl.font = .systemFont(ofSize: 11, weight: .medium)
    lbl.textColor = .secondaryLabel
    s.addArrangedSubview(sw)
    s.addArrangedSubview(lbl)
    return s
  }

  private func configJSON(yaw y: Double? = nil, pitch p: Double? = nil) -> String {
    let dict: [String: Any] = [
      "kind": kind,
      "yaw": y ?? yaw,
      "pitch": p ?? pitch,
      "zoom": zoom,
      "unfold": unfold,
      "net": net,
      "section": section,
      "secNx": secNx,
      "secNy": secNy,
      "secNz": secNz,
      "secOffset": secOffset,
      "sphere": sphere,
      "diagonals": diagonals,
      "ortho": ortho,
      "showNetCuts": showNetCuts,
      "dimA": dimA,
      "dimB": dimB,
      "dimC": dimC,
    ]
    guard let data = try? JSONSerialization.data(withJSONObject: dict),
      let str = String(data: data, encoding: .utf8)
    else { return "{}" }
    return str
  }

  private func fetchScene(yaw y: Double? = nil, pitch p: Double? = nil) -> [String: Any]? {
    guard let res = execBlock(["action": "render_3d", "cfg": configJSON(yaw: y, pitch: p)]),
      let raw = res["result"] as? String,
      let data = raw.data(using: .utf8),
      let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    else { return nil }
    return obj
  }

  private func renderScene() {
    let isRev = (kind == "revolution")
    unfoldLabel.text = isRev ? "旋转角" : "展开"
    unfoldVal.text = isRev ? String(format: "%.0f°", unfold * 360) : String(format: "%.0f%%", unfold * 100)

    guard let obj = fetchScene() else { return }
    if let names = obj["netNames"] as? [String], names != netNames {
      netNames = names
      if net >= names.count { net = 0 }
      updateNetMenu()
    } else if netNames.isEmpty {
      updateNetMenu()
    }

    canvas.printMono = printMono
    canvas.scene = obj
    if threeView {
      canvas.triad = [
        ("主视", fetchScene(yaw: 0.0, pitch: 0.0)),
        ("俯视", fetchScene(yaw: 0.0, pitch: 1.54)),
        ("左视", fetchScene(yaw: -Double.pi / 2, pitch: 0.0)),
      ]
    } else {
      canvas.triad = nil
    }
    canvas.setNeedsDisplay()

    if let m = obj["metrics"] as? [String: Any] {
      let vol = m["volume"] as? String ?? ""
      let area = m["surfaceArea"] as? String ?? ""
      let sr = m["sphereR"] as? String ?? ""
      let secA = m["sectionArea"] as? String ?? ""
      let secR = m["sectionRadius"] as? String ?? ""
      let sides = m["sectionSides"] as? Int ?? 0
      var parts: [String] = []
      if !vol.isEmpty { parts.append("V = \(vol)") }
      if !area.isEmpty { parts.append("S = \(area)") }
      if (sphere || kind == "sphere") && !sr.isEmpty { parts.append("R = \(sr)") }
      if section && !secA.isEmpty {
        parts.append(sides > 0 ? "\(sides)边形截面 S=\(secA)" : (secR.isEmpty ? "截面 S=\(secA)" : "截面 r=\(secR) S=\(secA)"))
      }
      metricsLabel.text = "  " + parts.joined(separator: "  ·  ") + "  "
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

  private func shareTikz() {
    guard let res = execBlock(["action": "export_3d_tikz", "cfg": configJSON()]),
      let tikz = res["tikz"] as? String, !tikz.isEmpty
    else { return }
    let av = UIActivityViewController(activityItems: [tikz], applicationActivities: nil)
    av.popoverPresentationController?.sourceView = view
    av.popoverPresentationController?.sourceRect = CGRect(x: view.bounds.maxX - 90, y: 40, width: 1, height: 1)
    present(av, animated: true)
  }

  @objc private func handleOrbit(_ g: UIPanGestureRecognizer) {
    let t = g.translation(in: canvas)
    g.setTranslation(.zero, in: canvas)
    yaw += Double(t.x) * 0.0085
    pitch = max(-1.54, min(1.54, pitch + Double(t.y) * 0.0085))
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
    updateKindButtons()
    canvas.setNeedsDisplay()
  }
}

private final class SM3DHLRCanvasView: UIView {
  var scene: [String: Any]?
  var triad: [(String, [String: Any]?)]?
  var printMono = false

  override func draw(_ rect: CGRect) {
    guard let ctx = UIGraphicsGetCurrentContext() else { return }
    let isDark = !printMono && traitCollection.userInterfaceStyle == .dark
    if printMono {
      ctx.setFillColor(UIColor.white.cgColor)
      ctx.fill(rect)
    }

    if let triad, !triad.isEmpty {
      let mainRect = CGRect(x: rect.minX, y: rect.minY, width: rect.width * 0.64, height: rect.height)
      if let scene { drawScene(ctx, scene, in: mainRect, isDark: isDark, scaleFactor: 0.24) }
      let paneW = rect.width * 0.36
      let paneH = rect.height / CGFloat(triad.count)
      let divColor = (isDark ? UIColor.white : UIColor.black).withAlphaComponent(0.10)
      ctx.setStrokeColor(divColor.cgColor)
      ctx.setLineWidth(1 / max(contentScaleFactor, 1))
      ctx.move(to: CGPoint(x: mainRect.maxX, y: rect.minY))
      ctx.addLine(to: CGPoint(x: mainRect.maxX, y: rect.maxY))
      ctx.strokePath()
      for (i, (label, subScene)) in triad.enumerated() {
        let subRect = CGRect(x: mainRect.maxX, y: rect.minY + paneH * CGFloat(i), width: paneW, height: paneH)
        if i > 0 {
          ctx.setStrokeColor(divColor.cgColor)
          ctx.move(to: CGPoint(x: subRect.minX, y: subRect.minY))
          ctx.addLine(to: CGPoint(x: subRect.maxX, y: subRect.minY))
          ctx.strokePath()
        }
        if let subScene { drawScene(ctx, subScene, in: subRect, isDark: isDark, scaleFactor: 0.19, showLabels: false) }
        let attrs: [NSAttributedString.Key: Any] = [
          .font: UIFont.systemFont(ofSize: 10.5, weight: .semibold),
          .foregroundColor: isDark ? UIColor(white: 0.72, alpha: 1) : UIColor.secondaryLabel,
        ]
        (label as NSString).draw(at: CGPoint(x: subRect.minX + 8, y: subRect.minY + 6), withAttributes: attrs)
      }
    } else if let scene {
      drawScene(ctx, scene, in: rect, isDark: isDark, scaleFactor: 0.19)
    }
  }

  private func drawScene(
    _ ctx: CGContext,
    _ scene: [String: Any],
    in rect: CGRect,
    isDark: Bool,
    scaleFactor: CGFloat,
    showLabels: Bool = true
  ) {
    let scale = min(rect.width, rect.height) * scaleFactor
    let cx = rect.midX
    let cy = rect.midY - (showLabels ? 6 : 0)
    let map: (Double, Double) -> CGPoint = { x, y in
      CGPoint(x: cx + CGFloat(x) * scale, y: cy - CGFloat(y) * scale)
    }
    let accent = printMono ? UIColor.black : SFDesignTokens.brandAccent.resolvedColor(with: traitCollection)

    if let sp = scene["sphere"] as? [String: Any],
      let scx = sp["cx"] as? Double, let scy = sp["cy"] as? Double, let sr = sp["r"] as? Double
    {
      let center = map(scx, scy)
      let rad = CGFloat(sr) * scale
      if !printMono {
        ctx.setFillColor(accent.withAlphaComponent(isDark ? 0.08 : 0.05).cgColor)
        ctx.fillEllipse(in: CGRect(x: center.x - rad, y: center.y - rad, width: rad * 2, height: rad * 2))
      }
      ctx.setStrokeColor(accent.withAlphaComponent(printMono ? 0.75 : 0.55).cgColor)
      ctx.setLineWidth(1.1)
      ctx.strokeEllipse(in: CGRect(x: center.x - rad, y: center.y - rad, width: rad * 2, height: rad * 2))
      drawPolyline(ctx, sp["eqDashed"], map: map, color: accent.withAlphaComponent(0.35), width: 0.9, dashed: true)
      drawPolyline(ctx, sp["eqSolid"], map: map, color: accent.withAlphaComponent(0.65), width: 1.0, dashed: false)
    }

    if let faces = scene["faces"] as? [[String: Any]] {
      for f in faces {
        guard let pts = f["pts"] as? [[Double]], pts.count >= 3 else { continue }
        let lum = CGFloat(f["lum"] as? Double ?? 0.5)
        let kind = f["kind"] as? String ?? ""
        ctx.beginPath()
        ctx.move(to: map(pts[0][0], pts[0][1]))
        for p in pts.dropFirst() where p.count >= 2 { ctx.addLine(to: map(p[0], p[1])) }
        ctx.closePath()
        if printMono {
          let gray = kind == "section" ? 0.80 : (0.88 + lum * 0.10)
          ctx.setFillColor(UIColor(white: gray, alpha: 0.55).cgColor)
        } else if kind == "section" {
          ctx.setFillColor(UIColor(red: 0.96, green: 0.45, blue: 0.07, alpha: isDark ? 0.32 : 0.24).cgColor)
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

    let solidColor = printMono ? UIColor.black : (isDark ? UIColor(white: 0.92, alpha: 0.95) : UIColor(red: 0.08, green: 0.12, blue: 0.22, alpha: 0.92))
    let hiddenColor = printMono ? UIColor(white: 0.32, alpha: 0.65) : (isDark ? UIColor(white: 0.65, alpha: 0.48) : UIColor(red: 0.25, green: 0.32, blue: 0.45, alpha: 0.42))
    let secColor = printMono ? UIColor.black : UIColor(red: 0.92, green: 0.38, blue: 0.04, alpha: 1.0)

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
          ctx.setLineWidth(hidden ? 1.2 : 2.0)
        } else if skind == "diagonal" {
          ctx.setStrokeColor(accent.withAlphaComponent(hidden ? 0.55 : 0.9).cgColor)
          ctx.setLineWidth(hidden ? 1.0 : 1.45)
        } else {
          ctx.setStrokeColor((hidden ? hiddenColor : solidColor).cgColor)
          ctx.setLineWidth(hidden ? 1.0 : 1.55)
        }
        ctx.setLineCap(.round)
        ctx.setLineDash(phase: 0, lengths: hidden ? [5, 4] : [])
        ctx.strokePath()
      }
      ctx.setLineDash(phase: 0, lengths: [])
    }

    if showLabels, let verts = scene["vertices"] as? [[String: Any]] {
      let pts = verts.compactMap { v -> CGPoint? in
        guard let x = v["x"] as? Double, let y = v["y"] as? Double else { return nil }
        return map(x, y)
      }
      let meanX = pts.isEmpty ? cx : pts.map(\.x).reduce(0, +) / CGFloat(pts.count)
      let meanY = pts.isEmpty ? cy : pts.map(\.y).reduce(0, +) / CGFloat(pts.count)
      for v in verts {
        guard let x = v["x"] as? Double, let y = v["y"] as? Double else { continue }
        let pt = map(x, y)
        let hidden = v["hidden"] as? Bool ?? false
        ctx.setFillColor((hidden ? hiddenColor : solidColor).cgColor)
        ctx.fillEllipse(in: CGRect(x: pt.x - 2.3, y: pt.y - 2.3, width: 4.6, height: 4.6))
        if let label = v["label"] as? String, !label.isEmpty {
          let dx = pt.x - meanX
          let dy = pt.y - meanY
          let len = max(1, hypot(dx, dy))
          let lx = pt.x + (dx / len) * 12 - 5
          let ly = pt.y + (dy / len) * 12 - 7
          let attrs: [NSAttributedString.Key: Any] = [
            .font: UIFont.systemFont(ofSize: 11.5, weight: .semibold),
            .foregroundColor: hidden ? hiddenColor : solidColor,
          ]
          (label as NSString).draw(at: CGPoint(x: lx, y: ly), withAttributes: attrs)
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
    for p in pts.dropFirst() where p.count >= 2 { ctx.addLine(to: map(p[0], p[1])) }
    ctx.setStrokeColor(color.cgColor)
    ctx.setLineWidth(width)
    ctx.setLineDash(phase: 0, lengths: dashed ? [4, 4] : [])
    ctx.strokePath()
    ctx.setLineDash(phase: 0, lengths: [])
  }
}
