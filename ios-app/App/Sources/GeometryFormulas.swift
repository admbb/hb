import UIKit

/// Accept touches on a formula or one of its controls, leaving the plot interactive elsewhere.
final class GeometryFormulas: UIView, UIGestureRecognizerDelegate {
  weak var host: UIViewController?
  var onChange: ((GeometryDocument, Bool) -> Void)?
  var onHighlight: (([String]) -> Void)?
  var onFraction: ((String?) -> Void)?
  var onEdit: ((Int) -> Void)?
  var evaluateConstant: ((String) -> Double?)?

  private var doc = GeometryDocument()
  private var data = GeometryFrame()
  private var panels: [Int: UIView] = [:]
  private var outputs: [Int: UIButton] = [:]
  private var controls: [(String, UISlider, UIButton)] = []
  private var signature: [String] = []
  private var dragIndex: Int?
  private var start = CGPoint.zero
  private var originalTransform = CGAffineTransform.identity
  private var candidate: Int?
  private var divide = false
  private var dwell: Timer?
  private let preview = UILabel()
  private let ink = UIColor.label
  private let accent = UIColor.systemBlue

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
    let next =
      [visibility]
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
      dragIndex = nil
      panels.values.forEach { $0.removeFromSuperview() }
      panels.removeAll()
      outputs.removeAll()
      controls.removeAll()
      for (i, card) in doc.cards.enumerated() where !card.sketch || visibility != "hidden" {
        let panel = build(card, i)
        panel.alpha = card.sketch && visibility == "ghost" ? 0.2 : 1
        panel.isUserInteractionEnabled = panel.alpha > 0.5
        panels[i] = panel
        addSubview(panel)
      }
    }
    for (i, out) in outputs {
      let card = doc.cards[i]
      let result = data.results[card.expr]
      let val = result?.value.map { String(format: "%.3f", $0) } ?? "未定义"
      let exact = result?.exact ?? ""
      let text = card.symbolic && !exact.isEmpty ? exact : val
      let locked = result?.constant == true
      if locked && out.currentTitle?.contains("定值") != true {
        out.alpha = 0.55
        UIView.animate(withDuration:0.24) { out.alpha = 1 }
      }
      out.setTitle(
        result?.error == nil ? "= " + text + (locked ? "  定值" : "") : "检查算式", for: .normal)
      out.setTitleColor(
        result?.error != nil ? .systemRed : (locked ? MathSVGIcon.colorFromHex("#047857") : ink), for: .normal)
      out.accessibilityLabel = "切换符号值 " + text
    }
    for (k, slider, label) in controls {
      let value = doc.params[k] ?? 1
      let range = interval(k)
      if !slider.isTracking {
        slider.minimumValue = Float(range.0)
        slider.maximumValue = Float(range.1)
        slider.value = Float(value)
      }
      label.setTitle("\(k) = " + String(format: "%.4g", value), for: .normal)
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
      x: max(5, min(bounds.width - size.width - 5, p.x)),
      y: max(4, min(bounds.height - size.height - 5, p.y)))
  }

  private func build(_ card: GeometryCard, _ i: Int) -> UIView {
    let root = stack(.vertical, spacing: 0)
    root.alignment = .leading
    root.backgroundColor = .clear
    root.layer.shadowColor = UIColor.systemBackground.cgColor
    root.layer.shadowOpacity = 1
    root.layer.shadowRadius = 4
    root.layer.shadowOffset = .zero
    let edit = UITapGestureRecognizer(target:self, action:#selector(editCard))
    edit.numberOfTapsRequired = 2
    root.addGestureRecognizer(edit)
    root.layer.cornerRadius = 11
    root.isLayoutMarginsRelativeArrangement = true
    root.layoutMargins = UIEdgeInsets(top: 2, left: 8, bottom: 4, right: 8)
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
      button(card.temporary ? "仅本镜" : "延续", color: card.temporary ? .systemOrange : .secondaryLabel)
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
    let more = UIButton(type:.system)
    more.setImage(UIImage(systemName:"ellipsis.circle"),for:.normal)
    more.accessibilityLabel = "算式操作"
    more.showsMenuAsPrimaryAction = true
    more.menu = UIMenu(children:tools.arrangedSubviews.compactMap { v -> UIAction? in
      guard let b = v as? UIButton, let title = b.currentTitle else { return nil }
      return UIAction(title:title == "×" ? "移除算式" : title,attributes:title == "×" ? .destructive : []) { _ in b.sendActions(for:.touchUpInside) }
    })
    let line = stack(.horizontal, spacing: 6)
    let font: CGFloat = card.large ? 26 : 19
    let tokens = tokenize(card.expr)
    line.addArrangedSubview(expression(tokens, 0..<tokens.count, i, font, 0))
    let out = button("=", font: font, color: ink) { me, _ in
      if me.data.results[card.expr]?.error != nil {
        me.onEdit?(i)
        return
      }
      me.doc.cards[i].symbolic.toggle()
      me.publish()
    }
    outputs[i] = out
    line.addArrangedSubview(out)
    line.addArrangedSubview(more)
    root.addArrangedSubview(line)
    for key in data.results[card.expr]?.params ?? [] {
      let row = stack(.horizontal)
      let label = button(key, color: ink) { me, _ in me.editParameter(key) }
      let slider = UISlider()
      slider.accessibilityLabel = "参数 " + key
      slider.widthAnchor.constraint(equalToConstant: 96).isActive = true
      slider.addAction(
        UIAction { [weak self, weak slider] _ in
          guard let self, let slider else { return }
          let x = Double(slider.value)
          let stops = [0.5,sqrt(2.0)/2,1,sqrt(3.0)]
          self.doc.params[key] = stops.first { abs($0-x) < 0.025 } ?? x
          self.publish(!slider.isTracking)
        }, for: .valueChanged)
      slider.addAction(
        UIAction { [weak self] _ in self?.publish() },
        for: [.touchUpInside, .touchUpOutside, .touchCancel])
      controls.append((key, slider, label))
      row.addArrangedSubview(label)
      row.addArrangedSubview(slider)
      for tick in ["½", "√2/2", "√3/2", "1", "√3"] {
        row.addArrangedSubview(
          button(tick) { me, _ in
            let raw = tick == "½" ? "1/2" : tick
            if let val = me.evaluateConstant?(raw) ?? Double(raw) { me.setParameter(key, val) }
          })
      }
      root.addArrangedSubview(row)
    }
    return root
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

  private func cancelMerge() {
    dwell?.invalidate()
    dwell = nil
    candidate = nil
    preview.removeFromSuperview()
  }

  @objc private func hoverFormula(_ hover: UIHoverGestureRecognizer) {
    guard let v = hover.view, doc.cards.indices.contains(v.tag) else { return }
    switch hover.state {
    case .began, .changed:
      let button = v.hitTest(hover.location(in: v), with: nil) as? UIButton
      if let name = button?.currentTitle, data.metrics[name] != nil {
        onHighlight?([name])
        return
      }
      let expression = doc.cards[v.tag].expr
      onFraction?(expression)
      onHighlight?(data.metrics.keys.filter { expression.contains($0) })
    default: onHighlight?([]); onFraction?(nil)
    }
  }

  @objc private func editCard(_ g:UITapGestureRecognizer) {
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
      bringSubviewToFront(panel)
    case .changed:
      let delta = gesture.translation(in: self)
      let p = clamped(CGPoint(x: start.x + delta.x, y: start.y + delta.y), panel.frame.size)
      panel.layer.setAffineTransform(originalTransform.concatenating(CGAffineTransform(translationX:p.x-start.x,y:p.y-start.y)))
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
        self.preview.text = self.divide ? "  松开合并成分式  " : "  松开相加  "
        self.preview.backgroundColor = .systemBlue
        self.preview.textColor = .white
        self.preview.font = .systemFont(ofSize: 13, weight: .medium)
        self.preview.sizeToFit()
        self.preview.frame.origin = self.clamped(
          CGPoint(x: v.frame.minX, y: v.frame.minY - 20), self.preview.bounds.size)
        self.addSubview(self.preview)
      }
      dwell = timer
      RunLoop.main.add(timer, forMode: .common)
    case .ended:
      dragIndex = nil
      defer { cancelMerge() }
      if let j = candidate, preview.superview != nil {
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
      dragIndex = nil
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
        fraction.addArrangedSubview(expression(tokens, lhs, i, max(14, font * 0.92), depth + 1))
        let line = UIButton(type: .system)
        line.accessibilityLabel = "分式操作"
        line.addAction(UIAction { [weak self] _ in self?.onFraction?(tokens.joined()) },for:.touchDown)
        line.addAction(UIAction { [weak self] _ in self?.onFraction?(nil) },for:[.touchUpInside,.touchCancel,.touchUpOutside,.menuActionTriggered])
        line.heightAnchor.constraint(equalToConstant: 17).isActive = true
        let rule = UIView()
        rule.backgroundColor = ink
        rule.translatesAutoresizingMaskIntoConstraints = false
        rule.isUserInteractionEnabled = false
        line.addSubview(rule)
        NSLayoutConstraint.activate([
          rule.leadingAnchor.constraint(equalTo: line.leadingAnchor),
          rule.trailingAnchor.constraint(equalTo: line.trailingAnchor),
          rule.centerYAnchor.constraint(equalTo: line.centerYAnchor),
          rule.heightAnchor.constraint(equalToConstant: 1.5),
        ])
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
        fraction.addArrangedSubview(expression(tokens, rhs, i, max(14, font * 0.92), depth + 1))
        return fraction
      }
      row.addArrangedSubview(expression(tokens, lhs, i, font, depth + 1))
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
        ref.setTitle(word, for: .normal)
        ref.titleLabel?.font =
          UIFont(name: "Georgia-Italic", size: font) ?? .italicSystemFont(ofSize: font)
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
    label.text = text
    label.font = UIFont(name: "Georgia", size: size) ?? .systemFont(ofSize: size)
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
