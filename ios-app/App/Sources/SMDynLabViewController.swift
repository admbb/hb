import UIKit

/// Complete native iPad Dynamic Geometry Free-Expression & Multi-Series Sweep Lab (m13 `dynexpr.rs`).
/// Covers multi-line expressions, custom `xExpr` parametric axis, dimension & ratio cancellation
/// checking, sweep resolution presets (`60`/`140`/`280`), robust Y clipping, invariant/exact readout,
/// local extrema markers, and interactive touch-scrubbing crosshair.
@MainActor
final class SMDynLabViewController: UIViewController, UITextViewDelegate, UITextFieldDelegate {
  struct DriverOption {
    let index: Int
    let name: String
  }

  struct TokenOption {
    let nodeIndex: Int
    let name: String
    let dim: String
    let value: Double
  }

  private let execBlock: ([String: Any]) -> [String: Any]?
  var onPinned: (() -> Void)?
  var embedded = false
  private let drivers: [DriverOption]
  private let tokens: [TokenOption]
  private let paramNames: [String]
  private let paramVals: [Double]

  private var selectedDriver = 0
  private var steps = 140
  private var lastValidLines: [String] = []
  private let exprView = UITextView()
  private let pinBtn = SFDesignTokens.button(type: .system)
  private let xExprField = UITextField()
  private let stepsSeg = UISegmentedControl(items: ["60", "140", "280"])
  private let statusLabel = UILabel()
  private let driverBtn = SFDesignTokens.button(type: .system)
  private let chart = SMDynSweepChartView()
  private let metaLabel = UILabel()

  private let palette: [UIColor] = [
    UIColor(red: 0.00, green: 0.48, blue: 1.00, alpha: 1),
    UIColor(red: 0.49, green: 0.23, blue: 0.93, alpha: 1),
    UIColor(red: 0.96, green: 0.45, blue: 0.07, alpha: 1),
    UIColor(red: 0.06, green: 0.65, blue: 0.47, alpha: 1),
  ]

  init(
    drivers: [DriverOption],
    tokens: [TokenOption],
    paramNames: [String],
    paramVals: [Double],
    exec: @escaping ([String: Any]) -> [String: Any]?
  ) {
    self.drivers = drivers
    self.tokens = tokens
    self.paramNames = paramNames
    self.paramVals = paramVals
    self.execBlock = exec
    super.init(nibName: nil, bundle: nil)
    modalPresentationStyle = .pageSheet
    preferredContentSize = CGSize(width: 660, height: 720)
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) { fatalError() }

  private var hairlineWidth: CGFloat { 1.0 / max(traitCollection.displayScale, 1.0) }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemGroupedBackground
    buildUI()
    if let first = tokens.first {
      exprView.text = "\(first.name)\n\(first.name)^2"
    } else {
      exprView.text = "2*a + 1"
    }
    evaluateAndSweep()
  }

  private func buildUI() {
    let header = UIView()
    header.translatesAutoresizingMaskIntoConstraints = false
    let title = UILabel()
    title.text = "自由表达式与动态双视口"
    title.font = .systemFont(ofSize: 18, weight: .semibold)
    title.textColor = .label
    title.translatesAutoresizingMaskIntoConstraints = false
    var pinCfg = UIButton.Configuration.tinted()
    pinCfg.title = "钉住到画布"
    pinCfg.image = UIImage(systemName: "pin")
    pinCfg.imagePadding = 5
    pinCfg.cornerStyle = .capsule
    pinCfg.baseForegroundColor = SFDesignTokens.brandText
    pinCfg.contentInsets = NSDirectionalEdgeInsets(top: 5, leading: 10, bottom: 5, trailing: 10)
    pinBtn.configuration = pinCfg
    pinBtn.accessibilityIdentifier = "dynlab.pin"
    pinBtn.translatesAutoresizingMaskIntoConstraints = false
    pinBtn.addAction(UIAction { [weak self] _ in self?.pinValidLinesToCanvas() }, for: .touchUpInside)

    let closeBtn = SFDesignTokens.button(type: .close)
    closeBtn.isHidden = embedded
    closeBtn.accessibilityLabel = "关闭自由表达式实验室"
    closeBtn.translatesAutoresizingMaskIntoConstraints = false
    closeBtn.addAction(UIAction { [weak self] _ in self?.dismiss(animated: true) }, for: .touchUpInside)
    let sep = UIView()
    sep.backgroundColor = UIColor.separator.withAlphaComponent(0.45)
    sep.translatesAutoresizingMaskIntoConstraints = false
    header.addSubview(title)
    header.addSubview(pinBtn)
    header.addSubview(closeBtn)
    header.addSubview(sep)
    view.addSubview(header)

    let card = UIStackView()
    card.axis = .vertical
    card.spacing = 8
    card.isLayoutMarginsRelativeArrangement = true
    card.layoutMargins = UIEdgeInsets(top: 12, left: 16, bottom: 12, right: 16)
    card.backgroundColor = .secondarySystemGroupedBackground
    card.layer.cornerRadius = 14
    card.layer.cornerCurve = .continuous
    card.layer.borderWidth = hairlineWidth
    card.layer.borderColor = UIColor.separator.withAlphaComponent(0.35).cgColor
    card.translatesAutoresizingMaskIntoConstraints = false

    let hintLbl = UILabel()
    hintLbl.text = "每行一条表达式（支持多曲线同屏对比与比值消元检测）"
    hintLbl.font = .systemFont(ofSize: 11.5)
    hintLbl.textColor = .secondaryLabel
    card.addArrangedSubview(hintLbl)

    exprView.font = .monospacedSystemFont(ofSize: 13.5, weight: .medium)
    exprView.backgroundColor = .tertiarySystemGroupedBackground
    exprView.layer.cornerRadius = 10
    exprView.layer.cornerCurve = .continuous
    exprView.autocorrectionType = .no
    exprView.autocapitalizationType = .none
    exprView.delegate = self
    exprView.textContainerInset = UIEdgeInsets(top: 8, left: 8, bottom: 8, right: 8)
    exprView.heightAnchor.constraint(equalToConstant: 72).isActive = true
    exprView.accessibilityIdentifier = "dynlab.expr"
    card.addArrangedSubview(exprView)

    // Token & Param quick-insert chips
    let allChipNames = tokens.map(\.name) + paramNames
    if !allChipNames.isEmpty {
      let chipScroll = UIScrollView()
      chipScroll.showsHorizontalScrollIndicator = false
      let chipStack = UIStackView()
      chipStack.axis = .horizontal
      chipStack.spacing = 6
      chipStack.translatesAutoresizingMaskIntoConstraints = false
      chipScroll.addSubview(chipStack)
      NSLayoutConstraint.activate([
        chipStack.topAnchor.constraint(equalTo: chipScroll.contentLayoutGuide.topAnchor),
        chipStack.bottomAnchor.constraint(equalTo: chipScroll.contentLayoutGuide.bottomAnchor),
        chipStack.leadingAnchor.constraint(equalTo: chipScroll.contentLayoutGuide.leadingAnchor),
        chipStack.trailingAnchor.constraint(equalTo: chipScroll.contentLayoutGuide.trailingAnchor),
        chipStack.heightAnchor.constraint(equalToConstant: 26),
        chipScroll.heightAnchor.constraint(equalToConstant: 26),
      ])
      for nm in allChipNames.prefix(16) {
        var c = UIButton.Configuration.tinted()
        c.title = nm
        c.baseForegroundColor = SFDesignTokens.brandText
        c.cornerStyle = .capsule
        c.contentInsets = NSDirectionalEdgeInsets(top: 2, leading: 9, bottom: 2, trailing: 9)
        let b = SFDesignTokens.button(configuration: c, primaryAction: UIAction { [weak self] _ in
          guard let self else { return }
          self.exprView.insertText(nm)
          self.evaluateAndSweep()
        })
        chipStack.addArrangedSubview(b)
      }
      card.addArrangedSubview(chipScroll)
    }

    // Custom X-Axis (xExpr) + Resolution + Run Row
    let cfgRow = UIStackView()
    cfgRow.axis = .horizontal
    cfgRow.spacing = 8
    cfgRow.alignment = .center
    xExprField.placeholder = "横轴 X（留空=动点 t）"
    xExprField.font = .monospacedSystemFont(ofSize: 12.5, weight: .regular)
    xExprField.borderStyle = .roundedRect
    xExprField.autocorrectionType = .no
    xExprField.autocapitalizationType = .none
    xExprField.delegate = self
    xExprField.accessibilityIdentifier = "dynlab.xExpr"
    stepsSeg.selectedSegmentIndex = 1
    stepsSeg.widthAnchor.constraint(equalToConstant: 128).isActive = true
    stepsSeg.addAction(UIAction { [weak self] _ in
      guard let self else { return }
      self.steps = [60, 140, 280][max(0, self.stepsSeg.selectedSegmentIndex)]
      self.evaluateAndSweep()
    }, for: .valueChanged)
    var runCfg = UIButton.Configuration.filled()
    runCfg.title = "扫频"
    runCfg.baseBackgroundColor = SFDesignTokens.primaryFill
    runCfg.baseForegroundColor = .white
    runCfg.cornerStyle = .medium
    let runBtn = SFDesignTokens.button(configuration: runCfg, primaryAction: UIAction { [weak self] _ in
      self?.view.endEditing(true)
      self?.evaluateAndSweep()
    })
    runBtn.widthAnchor.constraint(equalToConstant: 60).isActive = true
    cfgRow.addArrangedSubview(xExprField)
    cfgRow.addArrangedSubview(stepsSeg)
    cfgRow.addArrangedSubview(runBtn)
    card.addArrangedSubview(cfgRow)

    // Driver + Status Summary
    let drvRow = UIStackView()
    drvRow.axis = .horizontal
    drvRow.alignment = .center
    drvRow.spacing = 8
    let drvLbl = UILabel()
    drvLbl.text = "驱动动点"
    drvLbl.font = .systemFont(ofSize: 12.5, weight: .medium)
    drvLbl.textColor = .secondaryLabel
    driverBtn.showsMenuAsPrimaryAction = true
    updateDriverMenu()
    drvRow.addArrangedSubview(drvLbl)
    drvRow.addArrangedSubview(UIView())
    drvRow.addArrangedSubview(driverBtn)
    card.addArrangedSubview(drvRow)

    statusLabel.font = .monospacedDigitSystemFont(ofSize: 11.5, weight: .medium)
    statusLabel.numberOfLines = 0
    card.addArrangedSubview(statusLabel)
    view.addSubview(card)

    chart.translatesAutoresizingMaskIntoConstraints = false
    chart.backgroundColor = .secondarySystemGroupedBackground
    chart.layer.cornerRadius = 16
    chart.layer.cornerCurve = .continuous
    chart.layer.borderWidth = hairlineWidth
    chart.layer.borderColor = UIColor.separator.withAlphaComponent(0.35).cgColor
    chart.clipsToBounds = true
    chart.onScrub = { [weak self] msg in
      if let msg { self?.metaLabel.text = msg }
    }
    view.addSubview(chart)

    metaLabel.font = .monospacedDigitSystemFont(ofSize: 11.5, weight: .medium)
    metaLabel.textColor = .secondaryLabel
    metaLabel.textAlignment = .center
    metaLabel.numberOfLines = 2
    metaLabel.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(metaLabel)

    NSLayoutConstraint.activate([
      header.topAnchor.constraint(equalTo: embedded ? view.safeAreaLayoutGuide.topAnchor : view.topAnchor, constant: embedded ? 4 : 0),
      header.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      header.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      header.heightAnchor.constraint(equalToConstant: embedded ? 44 : 54),
      title.leadingAnchor.constraint(equalTo: header.leadingAnchor, constant: 20),
      title.centerYAnchor.constraint(equalTo: header.centerYAnchor),
      closeBtn.trailingAnchor.constraint(equalTo: header.trailingAnchor, constant: -16),
      closeBtn.centerYAnchor.constraint(equalTo: header.centerYAnchor),
      pinBtn.trailingAnchor.constraint(equalTo: closeBtn.leadingAnchor, constant: -10),
      pinBtn.centerYAnchor.constraint(equalTo: header.centerYAnchor),
      sep.leadingAnchor.constraint(equalTo: header.leadingAnchor),
      sep.trailingAnchor.constraint(equalTo: header.trailingAnchor),
      sep.bottomAnchor.constraint(equalTo: header.bottomAnchor),
      sep.heightAnchor.constraint(equalToConstant: hairlineWidth),

      card.topAnchor.constraint(equalTo: header.bottomAnchor, constant: 10),
      card.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
      card.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),

      chart.topAnchor.constraint(equalTo: card.bottomAnchor, constant: 10),
      chart.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
      chart.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),
      chart.bottomAnchor.constraint(equalTo: metaLabel.topAnchor, constant: -8),

      metaLabel.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 20),
      metaLabel.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -20),
      metaLabel.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -10),
      metaLabel.heightAnchor.constraint(greaterThanOrEqualToConstant: 26),
    ])
  }

  private func updateDriverMenu() {
    guard !drivers.isEmpty else {
      driverBtn.setTitle("当前画板无路径动点", for: .normal)
      driverBtn.isEnabled = false
      return
    }
    driverBtn.isEnabled = true
    let cur = drivers[min(max(0, selectedDriver), drivers.count - 1)]
    driverBtn.setTitle("\(cur.name) ⌄", for: .normal)
    driverBtn.menu = UIMenu(children: drivers.enumerated().map { idx, drv in
      UIAction(title: drv.name, state: idx == selectedDriver ? .on : .off) { [weak self] _ in
        guard let self else { return }
        self.selectedDriver = idx
        self.updateDriverMenu()
        self.evaluateAndSweep()
      }
    })
  }

  private func evaluateAndSweep() {
    let lines = (exprView.text ?? "")
      .components(separatedBy: .newlines)
      .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
      .filter { !$0.isEmpty }

    let namesCsv = tokens.map(\.name).joined(separator: ",")
    let dimsCsv = tokens.map(\.dim).joined(separator: ",")
    let tVals = tokens.map(\.value)
    let nodeIds = tokens.map(\.nodeIndex)
    let pNamesCsv = paramNames.joined(separator: ",")
    let xExpr = (xExprField.text ?? "").trimmingCharacters(in: .whitespacesAndNewlines)

    guard !lines.isEmpty else {
      statusLabel.text = "请输入至少一条表达式"
      statusLabel.textColor = .secondaryLabel
      chart.allSeries = []
      chart.setNeedsDisplay()
      return
    }

    let summary = NSMutableAttributedString()
    var validLines: [String] = []
    for (idx, expr) in lines.enumerated() {
      if idx > 0 { summary.append(NSAttributedString(string: "\n")) }
      let color = palette[idx % palette.count]
      guard let pRes = execBlock([
        "action": "parse_dyn_expr",
        "expr": expr,
        "tokenNamesCsv": namesCsv,
        "tokenDimsCsv": dimsCsv,
      ]),
        let raw = pRes["result"] as? String,
        let data = raw.data(using: .utf8),
        let parsed = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
      else { continue }

      if parsed["ok"] as? Bool != true {
        let err = parsed["error"] as? String ?? "语法错误"
        summary.append(NSAttributedString(string: "✕ \(expr)：\(err)", attributes: [.foregroundColor: UIColor.systemRed]))
        continue
      }

      validLines.append(expr)
      let dim = parsed["dim"] as? String ?? "scalar"
      let dimShort: String = switch dim {
      case "length": "L"
      case "area": "L²"
      case "angle": "∠"
      case "scalar": "比值/无量纲"
      default: "复合"
      }
      let isRatio = parsed["isRatio"] as? Bool ?? false
      let eRes = execBlock([
        "action": "eval_dyn_expr",
        "expr": expr,
        "tokenNamesCsv": namesCsv,
        "tokenVals": tVals,
        "paramNamesCsv": pNamesCsv,
        "paramVals": paramVals,
      ])
      let valStr: String
      if let v = eRes?["value"] as? Double, v.isFinite {
        valStr = String(format: "%.4f", v)
      } else {
        valStr = "无定义"
      }
      summary.append(NSAttributedString(string: "● ", attributes: [.foregroundColor: color]))
      let ratioTag = isRatio ? " · 比值式" : ""
      summary.append(NSAttributedString(string: "\(expr) = \(valStr)  [\(dimShort)\(ratioTag)]", attributes: [.foregroundColor: UIColor.label]))
    }
    statusLabel.attributedText = summary
    lastValidLines = validLines
    pinBtn.isEnabled = !validLines.isEmpty

    guard !validLines.isEmpty, !drivers.isEmpty else {
      chart.allSeries = []
      chart.setNeedsDisplay()
      metaLabel.text = drivers.isEmpty ? "在画板中放置「曲线上的点」或「对象上的点」后可联动扫频" : ""
      return
    }

    let drv = drivers[min(max(0, selectedDriver), drivers.count - 1)]
    guard let sRes = execBlock([
      "action": "sweep_dyn_exprs",
      "driverIdx": drv.index,
      "steps": steps,
      "exprsSep": validLines.joined(separator: "\n"),
      "tokenNamesCsv": namesCsv,
      "tokenNodeIds": nodeIds,
      "paramNamesCsv": pNamesCsv,
      "paramVals": paramVals,
      "xExpr": xExpr,
    ]),
      let sRaw = sRes["result"] as? String,
      let sData = sRaw.data(using: .utf8),
      let swept = (try? JSONSerialization.jsonObject(with: sData)) as? [String: Any],
      swept["ok"] as? Bool == true,
      let arr = swept["series"] as? [[String: Any]]
    else {
      chart.allSeries = []
      chart.setNeedsDisplay()
      metaLabel.text = "当前表达式不含随驱动点变化的几何量或 xExpr 无效"
      return
    }

    chart.xs = swept["xs"] as? [Double] ?? []
    chart.names = validLines
    chart.palette = palette
    chart.allSeries = arr
    chart.setNeedsDisplay()

    var infos: [String] = []
    for (i, s) in arr.enumerated() {
      let nm = validLines.indices.contains(i) ? validLines[i] : "y\(i + 1)"
      var part = nm
      if s["invariant"] as? Bool == true {
        let ex = s["exactVal"] as? String ?? ""
        part += ex.isEmpty ? " 恒定" : " = \(ex)(恒定)"
      }
      if s["clipped"] as? Bool == true { part += " [已裁剪]" }
      if let ex = s["extrema"] as? [[Double]], !ex.isEmpty { part += " · \(ex.count)极值" }
      infos.append(part)
    }
    metaLabel.text = infos.joined(separator: "   |   ") + (xExpr.isEmpty ? "" : "   (横轴: \(xExpr))")
  }

  private func pinValidLinesToCanvas() {
    guard !lastValidLines.isEmpty else { return }
    for (i, expr) in lastValidLines.enumerated() {
      let id = "pf_dyn_\(Int(Date().timeIntervalSince1970 * 1000))_\(i)"
      _ = execBlock([
        "action": "pin_formula",
        "id": id,
        "expr": expr,
        "x": 24.0,
        "y": 92.0 + Double(i) * 44.0,
        "scale": "M",
        "showExact": true,
      ])
    }
    onPinned?()
    metaLabel.text = "已将 \(lastValidLines.count) 条算式钉住到画布（可拖拽位置、切 M/L/XL 或点 × 移除）"
  }

  func textViewDidChange(_ textView: UITextView) {
    evaluateAndSweep()
  }

  func textFieldShouldReturn(_ textField: UITextField) -> Bool {
    textField.resignFirstResponder()
    evaluateAndSweep()
    return true
  }
}

private final class SMDynSweepChartView: UIView {
  var xs: [Double] = []
  var names: [String] = []
  var palette: [UIColor] = []
  var allSeries: [[String: Any]] = []
  var onScrub: ((String?) -> Void)?
  private var scrubIdx: Int?

  override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) { updateScrub(touches) }
  override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) { updateScrub(touches) }
  override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) { scrubIdx = nil; setNeedsDisplay(); onScrub?(nil) }
  override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) { scrubIdx = nil; setNeedsDisplay(); onScrub?(nil) }

  private func updateScrub(_ touches: Set<UITouch>) {
    guard let p = touches.first?.location(in: self), !xs.isEmpty, !allSeries.isEmpty else { return }
    let padLeft: CGFloat = 52
    let plotW = max(1, bounds.width - padLeft - 20)
    let ratio = Double(max(0, min(1, (p.x - padLeft) / plotW)))
    let idx = min(xs.count - 1, max(0, Int((ratio * Double(xs.count - 1)).rounded())))
    scrubIdx = idx
    setNeedsDisplay()
    var parts = [String(format: "x=%.3f", xs[idx])]
    for (i, s) in allSeries.enumerated() {
      if let ys = s["ys"] as? [Any], idx < ys.count, let y = ys[idx] as? Double, y.isFinite {
        let nm = names.indices.contains(i) ? names[i] : "y\(i + 1)"
        parts.append(String(format: "%@=%.3f", nm, y))
      }
    }
    onScrub?(parts.joined(separator: "   "))
  }

  override func draw(_ rect: CGRect) {
    guard let ctx = UIGraphicsGetCurrentContext() else { return }
    let pad = UIEdgeInsets(top: 24, left: 52, bottom: 28, right: 20)
    let plot = rect.inset(by: pad)
    let isDark = traitCollection.userInterfaceStyle == .dark

    guard !allSeries.isEmpty, !xs.isEmpty, plot.width > 10, plot.height > 10 else {
      let msg = "输入表达式并选择驱动动点即可实时扫频（支持多行对比与拖拽查值）" as NSString
      let attrs: [NSAttributedString.Key: Any] = [
        .font: UIFont.systemFont(ofSize: 12.5),
        .foregroundColor: UIColor.secondaryLabel,
      ]
      let sz = msg.size(withAttributes: attrs)
      msg.draw(at: CGPoint(x: rect.midX - sz.width / 2, y: rect.midY - sz.height / 2), withAttributes: attrs)
      return
    }

    var yMin = Double.infinity
    var yMax = -Double.infinity
    for s in allSeries {
      if let a = s["yMin"] as? Double, a.isFinite { yMin = min(yMin, a) }
      if let b = s["yMax"] as? Double, b.isFinite { yMax = max(yMax, b) }
    }
    if !yMin.isFinite || !yMax.isFinite { yMin = -1; yMax = 1 }
    if yMax - yMin < 1e-6 { yMin -= 0.5; yMax += 0.5 }
    let xMin = xs.min() ?? 0
    let xMaxRaw = xs.max() ?? 1
    let xMax = xMaxRaw - xMin < 1e-6 ? xMin + 1 : xMaxRaw

    let mapX: (Double) -> CGFloat = { x in plot.minX + CGFloat((x - xMin) / (xMax - xMin)) * plot.width }
    let mapY: (Double) -> CGFloat = { y in plot.maxY - CGFloat((y - yMin) / (yMax - yMin)) * plot.height }

    ctx.setStrokeColor((isDark ? UIColor.white : UIColor.black).withAlphaComponent(0.08).cgColor)
    ctx.setLineWidth(1 / max(contentScaleFactor, 1))
    for i in 0...4 {
      let gy = plot.minY + plot.height * CGFloat(i) / 4
      ctx.move(to: CGPoint(x: plot.minX, y: gy))
      ctx.addLine(to: CGPoint(x: plot.maxX, y: gy))
    }
    ctx.strokePath()

    let lblAttrs: [NSAttributedString.Key: Any] = [
      .font: UIFont.monospacedDigitSystemFont(ofSize: 10.5, weight: .regular),
      .foregroundColor: UIColor.secondaryLabel,
    ]
    for (v, py) in [(yMax, plot.minY - 6), ((yMin + yMax) * 0.5, plot.midY - 6), (yMin, plot.maxY - 6)] {
      (String(format: "%.2f", v) as NSString).draw(at: CGPoint(x: 6, y: py), withAttributes: lblAttrs)
    }

    ctx.saveGState()
    ctx.clip(to: plot.insetBy(dx: -2, dy: -2))
    for (si, s) in allSeries.enumerated() {
      guard let rawYs = s["ys"] as? [Any] else { continue }
      let color = palette.isEmpty ? SFDesignTokens.brandAccent : palette[si % palette.count]
      ctx.setStrokeColor(color.cgColor)
      ctx.setLineWidth(2.1)
      ctx.setLineJoin(.round)
      ctx.setLineCap(.round)
      var started = false
      for (i, item) in rawYs.enumerated() {
        guard i < xs.count, let y = item as? Double, y.isFinite else {
          started = false
          continue
        }
        let p = CGPoint(x: mapX(xs[i]), y: mapY(y))
        if !started { ctx.move(to: p); started = true }
        else { ctx.addLine(to: p) }
      }
      ctx.strokePath()

      if let extrema = s["extrema"] as? [[Double]] {
        for ex in extrema where ex.count >= 3 {
          let p = CGPoint(x: mapX(ex[1]), y: mapY(ex[2]))
          ctx.setFillColor(color.cgColor)
          ctx.fillEllipse(in: CGRect(x: p.x - 4, y: p.y - 4, width: 8, height: 8))
        }
      }
    }

    if let idx = scrubIdx, idx < xs.count {
      let sx = mapX(xs[idx])
      ctx.setStrokeColor((isDark ? UIColor.white : UIColor.black).withAlphaComponent(0.35).cgColor)
      ctx.setLineWidth(1)
      ctx.setLineDash(phase: 0, lengths: [4, 3])
      ctx.move(to: CGPoint(x: sx, y: plot.minY))
      ctx.addLine(to: CGPoint(x: sx, y: plot.maxY))
      ctx.strokePath()
      ctx.setLineDash(phase: 0, lengths: [])
      for (si, s) in allSeries.enumerated() {
        if let ys = s["ys"] as? [Any], idx < ys.count, let y = ys[idx] as? Double, y.isFinite {
          let color = palette.isEmpty ? SFDesignTokens.brandAccent : palette[si % palette.count]
          let pt = CGPoint(x: sx, y: mapY(y))
          ctx.setFillColor(color.cgColor)
          ctx.fillEllipse(in: CGRect(x: pt.x - 4.5, y: pt.y - 4.5, width: 9, height: 9))
        }
      }
    }
    ctx.restoreGState()
  }
}
