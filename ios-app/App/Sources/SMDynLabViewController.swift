import UIKit

/// Native iPad Dynamic Geometry Free-Expression & Linked Sweep Dual Viewport (m13 `dynexpr.rs`).
/// Uses live `parse_dyn_expr`, `eval_dyn_expr`, and `sweep_dyn_exprs` from `smapimath-core`.
@MainActor
final class SMDynLabViewController: UIViewController, UITextFieldDelegate {
  struct DriverOption {
    let index: Int
    let name: String
  }

  struct TokenOption {
    let nodeIndex: Int
    let name: String
    let dim: String // "length", "area", "angle", "scalar"
    let value: Double
  }

  private let execBlock: ([String: Any]) -> [String: Any]?
  private let drivers: [DriverOption]
  private let tokens: [TokenOption]
  private let paramNames: [String]
  private let paramVals: [Double]

  private var selectedDriver = 0
  private let exprField = UITextField()
  private let statusBadge = UILabel()
  private let valueLabel = UILabel()
  private let driverBtn = SFDesignTokens.button(type: .system)
  private let chart = SMDynSweepChartView()
  private let metaLabel = UILabel()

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
    modalPresentationStyle = .formSheet
    preferredContentSize = CGSize(width: 600, height: 640)
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) { fatalError() }

  private var hairlineWidth: CGFloat { 1.0 / max(traitCollection.displayScale, 1.0) }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemGroupedBackground
    buildUI()
    if let first = tokens.first {
      exprField.text = "\(first.name)^2"
    } else {
      exprField.text = "2*a + 1"
    }
    evaluateAndSweep()
  }

  private func buildUI() {
    let header = UIView()
    header.translatesAutoresizingMaskIntoConstraints = false
    let title = UILabel()
    title.text = "自由表达式与动态联动"
    title.font = .systemFont(ofSize: 18, weight: .semibold)
    title.textColor = .label
    title.translatesAutoresizingMaskIntoConstraints = false
    let closeBtn = SFDesignTokens.button(type: .close)
    closeBtn.accessibilityLabel = "关闭自由表达式实验室"
    closeBtn.translatesAutoresizingMaskIntoConstraints = false
    closeBtn.addAction(UIAction { [weak self] _ in self?.dismiss(animated: true) }, for: .touchUpInside)
    let sep = UIView()
    sep.backgroundColor = UIColor.separator.withAlphaComponent(0.45)
    sep.translatesAutoresizingMaskIntoConstraints = false
    header.addSubview(title)
    header.addSubview(closeBtn)
    header.addSubview(sep)
    view.addSubview(header)

    // Expression Card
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

    let inputRow = UIStackView()
    inputRow.axis = .horizontal
    inputRow.spacing = 8
    inputRow.alignment = .center
    exprField.placeholder = "输入动态表达式，例如 f + 2*a"
    exprField.font = .monospacedSystemFont(ofSize: 14, weight: .medium)
    exprField.borderStyle = .roundedRect
    exprField.autocorrectionType = .no
    exprField.autocapitalizationType = .none
    exprField.returnKeyType = .done
    exprField.delegate = self
    exprField.accessibilityIdentifier = "dynlab.expr"
    exprField.addAction(UIAction { [weak self] _ in self?.evaluateAndSweep() }, for: .editingChanged)

    var runCfg = UIButton.Configuration.filled()
    runCfg.title = "扫频"
    runCfg.baseBackgroundColor = SFDesignTokens.primaryFill
    runCfg.baseForegroundColor = .white
    runCfg.cornerStyle = .medium
    let runBtn = SFDesignTokens.button(configuration: runCfg, primaryAction: UIAction { [weak self] _ in
      self?.view.endEditing(true)
      self?.evaluateAndSweep()
    })
    runBtn.widthAnchor.constraint(equalToConstant: 68).isActive = true
    inputRow.addArrangedSubview(exprField)
    inputRow.addArrangedSubview(runBtn)
    card.addArrangedSubview(inputRow)

    // Token quick-insert chips
    if !tokens.isEmpty {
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
        chipStack.heightAnchor.constraint(equalToConstant: 28),
        chipScroll.heightAnchor.constraint(equalToConstant: 28),
      ])
      for tok in tokens.prefix(12) {
        var c = UIButton.Configuration.tinted()
        c.title = tok.name
        c.baseForegroundColor = SFDesignTokens.brandText
        c.cornerStyle = .capsule
        c.contentInsets = NSDirectionalEdgeInsets(top: 2, leading: 10, bottom: 2, trailing: 10)
        let b = SFDesignTokens.button(configuration: c, primaryAction: UIAction { [weak self] _ in
          guard let self else { return }
          self.exprField.insertText(tok.name)
          self.evaluateAndSweep()
        })
        chipStack.addArrangedSubview(b)
      }
      card.addArrangedSubview(chipScroll)
    }

    // Status + Live Value row
    let readRow = UIStackView()
    readRow.axis = .horizontal
    readRow.alignment = .center
    readRow.spacing = 8
    statusBadge.font = .systemFont(ofSize: 12, weight: .semibold)
    statusBadge.numberOfLines = 2
    valueLabel.font = .monospacedDigitSystemFont(ofSize: 15, weight: .semibold)
    valueLabel.textColor = .label
    valueLabel.textAlignment = .right
    valueLabel.setContentHuggingPriority(.required, for: .horizontal)
    readRow.addArrangedSubview(statusBadge)
    readRow.addArrangedSubview(valueLabel)
    card.addArrangedSubview(readRow)

    // Driver picker row
    let drvRow = UIStackView()
    drvRow.axis = .horizontal
    drvRow.alignment = .center
    drvRow.spacing = 8
    let drvLbl = UILabel()
    drvLbl.text = "驱动动点"
    drvLbl.font = .systemFont(ofSize: 13, weight: .medium)
    drvLbl.textColor = .secondaryLabel
    driverBtn.showsMenuAsPrimaryAction = true
    updateDriverMenu()
    drvRow.addArrangedSubview(drvLbl)
    drvRow.addArrangedSubview(UIView())
    drvRow.addArrangedSubview(driverBtn)
    card.addArrangedSubview(drvRow)
    view.addSubview(card)

    // Sweep Chart Card
    chart.translatesAutoresizingMaskIntoConstraints = false
    chart.backgroundColor = .secondarySystemGroupedBackground
    chart.layer.cornerRadius = 16
    chart.layer.cornerCurve = .continuous
    chart.layer.borderWidth = hairlineWidth
    chart.layer.borderColor = UIColor.separator.withAlphaComponent(0.35).cgColor
    chart.clipsToBounds = true
    view.addSubview(chart)

    metaLabel.font = .monospacedDigitSystemFont(ofSize: 12, weight: .medium)
    metaLabel.textColor = .secondaryLabel
    metaLabel.textAlignment = .center
    metaLabel.numberOfLines = 2
    metaLabel.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(metaLabel)

    NSLayoutConstraint.activate([
      header.topAnchor.constraint(equalTo: view.topAnchor),
      header.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      header.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      header.heightAnchor.constraint(equalToConstant: 56),
      title.leadingAnchor.constraint(equalTo: header.leadingAnchor, constant: 20),
      title.centerYAnchor.constraint(equalTo: header.centerYAnchor),
      closeBtn.trailingAnchor.constraint(equalTo: header.trailingAnchor, constant: -16),
      closeBtn.centerYAnchor.constraint(equalTo: header.centerYAnchor),
      sep.leadingAnchor.constraint(equalTo: header.leadingAnchor),
      sep.trailingAnchor.constraint(equalTo: header.trailingAnchor),
      sep.bottomAnchor.constraint(equalTo: header.bottomAnchor),
      sep.heightAnchor.constraint(equalToConstant: hairlineWidth),

      card.topAnchor.constraint(equalTo: header.bottomAnchor, constant: 12),
      card.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
      card.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),

      chart.topAnchor.constraint(equalTo: card.bottomAnchor, constant: 12),
      chart.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
      chart.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),
      chart.bottomAnchor.constraint(equalTo: metaLabel.topAnchor, constant: -8),

      metaLabel.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 20),
      metaLabel.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -20),
      metaLabel.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -12),
      metaLabel.heightAnchor.constraint(greaterThanOrEqualToConstant: 24),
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
    let expr = (exprField.text ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
    let namesCsv = tokens.map(\.name).joined(separator: ",")
    let dimsCsv = tokens.map(\.dim).joined(separator: ",")
    let tVals = tokens.map(\.value)
    let nodeIds = tokens.map(\.nodeIndex)
    let pNamesCsv = paramNames.joined(separator: ",")

    guard !expr.isEmpty else {
      statusBadge.text = "请输入表达式"
      statusBadge.textColor = .secondaryLabel
      valueLabel.text = "—"
      chart.series = nil
      chart.setNeedsDisplay()
      return
    }

    guard let pRes = execBlock([
      "action": "parse_dyn_expr",
      "expr": expr,
      "tokenNamesCsv": namesCsv,
      "tokenDimsCsv": dimsCsv,
    ]),
      let raw = pRes["result"] as? String,
      let data = raw.data(using: .utf8),
      let parsed = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    else { return }

    if parsed["ok"] as? Bool != true {
      let err = parsed["error"] as? String ?? "表达式有误"
      statusBadge.text = "✕ \(err)"
      statusBadge.textColor = .systemRed
      valueLabel.text = "—"
      chart.series = nil
      chart.setNeedsDisplay()
      metaLabel.text = ""
      return
    }

    let dim = parsed["dim"] as? String ?? "scalar"
    let dimText: String = switch dim {
    case "length": "量纲：长度 L"
    case "area": "量纲：面积 L²"
    case "angle": "量纲：角度 ∠"
    case "scalar": "量纲：无量纲 / 比值"
    default: "量纲：复合"
    }
    statusBadge.text = "✓ 语法合法 · \(dimText)"
    statusBadge.textColor = SFDesignTokens.brandText

    if let eRes = execBlock([
      "action": "eval_dyn_expr",
      "expr": expr,
      "tokenNamesCsv": namesCsv,
      "tokenVals": tVals,
      "paramNamesCsv": pNamesCsv,
      "paramVals": paramVals,
    ]),
      let v = eRes["value"] as? Double, v.isFinite
    {
      valueLabel.text = String(format: "= %.4f", v)
    } else {
      valueLabel.text = "无定义"
    }

    guard !drivers.isEmpty else {
      chart.series = nil
      chart.setNeedsDisplay()
      metaLabel.text = "在画板中放置「曲线上的点」或「对象上的点」后可联动扫频绘制曲线"
      return
    }

    let drv = drivers[min(max(0, selectedDriver), drivers.count - 1)]
    guard let sRes = execBlock([
      "action": "sweep_dyn_exprs",
      "driverIdx": drv.index,
      "steps": 140,
      "exprsSep": expr,
      "tokenNamesCsv": namesCsv,
      "tokenNodeIds": nodeIds,
      "paramNamesCsv": pNamesCsv,
      "paramVals": paramVals,
      "xExpr": "",
    ]),
      let sRaw = sRes["result"] as? String,
      let sData = sRaw.data(using: .utf8),
      let swept = (try? JSONSerialization.jsonObject(with: sData)) as? [String: Any],
      swept["ok"] as? Bool == true,
      let arr = swept["series"] as? [[String: Any]],
      let firstSeries = arr.first
    else {
      chart.series = nil
      chart.setNeedsDisplay()
      metaLabel.text = "当前表达式不含随驱动点变化的几何量"
      return
    }

    chart.xs = swept["xs"] as? [Double] ?? []
    chart.series = firstSeries
    chart.setNeedsDisplay()

    let yMin = firstSeries["yMin"] as? Double ?? 0
    let yMax = firstSeries["yMax"] as? Double ?? 1
    let inv = firstSeries["invariant"] as? Bool ?? false
    let exVal = firstSeries["exactVal"] as? String ?? ""
    let clipped = firstSeries["clipped"] as? Bool ?? false
    let extrema = firstSeries["extrema"] as? [[Double]] ?? []
    var info = String(format: "范围 [%.3f, %.3f]", yMin, yMax)
    if inv { info += exVal.isEmpty ? " · 恒定量" : " · 恒定 = \(exVal)" }
    if clipped { info += " · 已稳健裁剪离群值" }
    if !extrema.isEmpty { info += " · 检测到 \(extrema.count) 个极值" }
    metaLabel.text = info
  }

  func textFieldShouldReturn(_ textField: UITextField) -> Bool {
    textField.resignFirstResponder()
    evaluateAndSweep()
    return true
  }
}

private final class SMDynSweepChartView: UIView {
  var xs: [Double] = []
  var series: [String: Any]?

  override func draw(_ rect: CGRect) {
    guard let ctx = UIGraphicsGetCurrentContext() else { return }
    let pad = UIEdgeInsets(top: 24, left: 48, bottom: 28, right: 20)
    let plot = rect.inset(by: pad)
    let isDark = traitCollection.userInterfaceStyle == .dark

    guard let series, let rawYs = series["ys"] as? [Any], !rawYs.isEmpty, plot.width > 10, plot.height > 10 else {
      let msg = "输入表达式并选择驱动动点即可实时扫频" as NSString
      let attrs: [NSAttributedString.Key: Any] = [
        .font: UIFont.systemFont(ofSize: 13),
        .foregroundColor: UIColor.secondaryLabel,
      ]
      let sz = msg.size(withAttributes: attrs)
      msg.draw(at: CGPoint(x: rect.midX - sz.width / 2, y: rect.midY - sz.height / 2), withAttributes: attrs)
      return
    }

    let yMin = series["yMin"] as? Double ?? -1
    let yMaxRaw = series["yMax"] as? Double ?? 1
    let yMax = yMaxRaw - yMin < 1e-6 ? yMin + 1 : yMaxRaw
    let xMin = xs.min() ?? 0
    let xMaxRaw = xs.max() ?? 1
    let xMax = xMaxRaw - xMin < 1e-6 ? xMin + 1 : xMaxRaw

    let mapX: (Double) -> CGFloat = { x in plot.minX + CGFloat((x - xMin) / (xMax - xMin)) * plot.width }
    let mapY: (Double) -> CGFloat = { y in plot.maxY - CGFloat((y - yMin) / (yMax - yMin)) * plot.height }

    // Soft grid & axes
    ctx.setStrokeColor((isDark ? UIColor.white : UIColor.black).withAlphaComponent(0.08).cgColor)
    ctx.setLineWidth(1 / max(contentScaleFactor, 1))
    for i in 0...4 {
      let gy = plot.minY + plot.height * CGFloat(i) / 4
      ctx.move(to: CGPoint(x: plot.minX, y: gy))
      ctx.addLine(to: CGPoint(x: plot.maxX, y: gy))
    }
    ctx.strokePath()

    // Y labels
    let lblAttrs: [NSAttributedString.Key: Any] = [
      .font: UIFont.monospacedDigitSystemFont(ofSize: 10.5, weight: .regular),
      .foregroundColor: UIColor.secondaryLabel,
    ]
    for (v, py) in [(yMax, plot.minY - 6), ((yMin + yMax) * 0.5, plot.midY - 6), (yMin, plot.maxY - 6)] {
      (String(format: "%.2f", v) as NSString).draw(at: CGPoint(x: 6, y: py), withAttributes: lblAttrs)
    }

    // Swept curve
    let accent = SFDesignTokens.brandAccent.resolvedColor(with: traitCollection)
    ctx.saveGState()
    ctx.clip(to: plot.insetBy(dx: -2, dy: -2))
    ctx.setStrokeColor(accent.cgColor)
    ctx.setLineWidth(2.2)
    ctx.setLineJoin(.round)
    ctx.setLineCap(.round)
    var started = false
    for (i, item) in rawYs.enumerated() {
      guard i < xs.count, let y = item as? Double, y.isFinite else {
        started = false
        continue
      }
      let p = CGPoint(x: mapX(xs[i]), y: mapY(y))
      if !started {
        ctx.move(to: p)
        started = true
      } else {
        ctx.addLine(to: p)
      }
    }
    ctx.strokePath()

    // Extrema dots
    if let extrema = series["extrema"] as? [[Double]] {
      let orange = UIColor(red: 0.96, green: 0.45, blue: 0.07, alpha: 1)
      for ex in extrema where ex.count >= 3 {
        let p = CGPoint(x: mapX(ex[1]), y: mapY(ex[2]))
        ctx.setFillColor(orange.cgColor)
        ctx.fillEllipse(in: CGRect(x: p.x - 4, y: p.y - 4, width: 8, height: 8))
      }
    }
    ctx.restoreGState()
  }
}
