import UIKit

struct GeometryCard: Codable, Equatable {
  var id: String?
  var expr: String
  var x: Double = 20
  var y: Double = 70
  var large = false
  var symbolic = false
  var sketch = false
  var temporary = false
}

struct GeometryDocument: Codable, Equatable {
  var triangle = false
  var t = 0.38
  var radius = 4.0
  var half = 60.0
  var vertices: [String: [Double]] = [:]
  var cards: [GeometryCard] = []
  var params = ["k": 0.5, "c": 0.0, "a": 1.0, "b": 1.0, "m": 1.0, "n": 1.0]
  var ranges = ["k": [0.0, 2.0], "c": [-10.0, 10.0]]
  var main = ""
  var compare = ""
  var trace = false
  var split = 0.38
  var sketch: [String] = []
  var link = ""
  var syncParams = false
}

private typealias Fields = [String: Any]

struct GeometryResult {
  var value: Double?
  var exact: String
  var dim: String
  var params: [String]
  var error: String?
  var ys: [Double?]
  var lo: Double
  var hi: Double
  var extrema: [[Double]]
  var critical: [Double]
  var constant: Bool
  var clipped: Bool
  init(_ row: [String: Any] = [:]) {
    value = row["value"] as? Double
    exact = row["exact"] as? String ?? ""
    dim = row["dim"] as? String ?? ""
    params = row["params"] as? [String] ?? []
    error = row["error"] as? String
    ys = (row["ys"] as? [Any] ?? []).map { $0 as? Double }
    lo = row["lo"] as? Double ?? -1
    hi = row["hi"] as? Double ?? 1
    extrema = row["extrema"] as? [[Double]] ?? []
    critical = row["critical"] as? [Double] ?? []
    constant = row["constant"] as? Bool ?? false
    clipped = row["clipped"] as? Bool ?? false
  }
}

struct GeometryFrame {
  var points: [String: [Double]] = [:]
  var metrics: [String: Double] = [:]
  var results: [String: GeometryResult] = [:]
}

final class FreeGeometryController: UIViewController, UITextFieldDelegate {
  private let session: MathSession
  private let didClose: () -> Void
  private var doc = GeometryDocument()
  private var saved = GeometryDocument()
  private var undoStack: [GeometryDocument] = []
  private var redoStack: [GeometryDocument] = []
  private var data = GeometryFrame()
  private var snapped: Double?
  private var state: Fields = [:]
  private var visibility: String { state["vis"] as? String ?? "visible" }
  private var sketch: Bool { state["layer"] as? String == "construction" }
  private var mode: String { state["mode"] as? String ?? "off" }
  private var beat: Int { state["beat"] as? Int ?? 0 }
  private var count: Int { state["count"] as? Int ?? 0 }
  private let surface = GeometrySurface()
  private let formulas = GeometryFormulas()
  private let bar = UIStackView()
  private let trailing = UIStackView()
  private let graph = UIStackView()
  private let context = UIStackView()
  private let director = UIStackView()
  private let editor = UIStackView()
  private let input = UITextField()
  private let preview = UILabel()
  private let hint = UILabel()
  private var editingIndex: Int?
  private var chosen: [String] = []
  private var multi = false
  private var animation: CADisplayLink?
  private var startTime = 0.0
  private var original: [String: [Double]] = [:]
  private var graphOpen: Bool { !doc.main.isEmpty }
  private var tokens: [String] {
    doc.triangle
      ? ["PA", "PB", "PC", "PE", "PF", "BC", "S△PAB", "S△PAC"]
      : ["PA", "PB", "PD", "DI", "PH", "AB", "R", "∠APB", "S△PAB"]
  }

  init(session: MathSession, didClose: @escaping () -> Void) {
    self.session = session
    self.didClose = didClose
    super.init(nibName: nil, bundle: nil)
  }
  required init?(coder: NSCoder) { fatalError() }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    view.addSubview(surface)
    view.addSubview(formulas)
    formulas.host = self
    formulas.onHighlight = { [weak self] ids in self?.surface.highlights = ids }
    formulas.onFraction = { [weak self] text in
      guard let self else { return }
      let parts = (text ?? "").split(separator:"/")
      self.surface.denominator = parts.count == 2 ? self.tokens.filter { parts[1].contains($0) } : []
      if let first = parts.first { self.surface.highlights = self.tokens.filter { first.contains($0) } }
      else { self.surface.highlights = [] }
    }
    formulas.evaluateConstant = { [weak self] text in self?.evaluate(text)?.value }
    formulas.onEdit = { [weak self] i in
      guard let self, self.doc.cards.indices.contains(i) else { return }
      self.edit(self.doc.cards[i].expr, index: i)
    }
    formulas.onChange = { [weak self] d, end in
      guard let self else { return }
      self.doc = d
      self.refresh(end: end)
    }
    surface.onPick = { [weak self] in self?.pick($0) }
    surface.onDrag = { [weak self] driver, xy, end in
      guard let self else { return }
      self.stopAnimation()
      if driver == "split" { self.doc.split = min(0.60, max(0.28, xy.first ?? 0.4)) }
      self.refresh(end: end, driver: driver, drag: xy)
    }
    surface.onHover = { [weak self] name in
      guard let self else { return }
      self.hint.text =
        self.data.metrics[name].map { name + String(format: " = %.3f", $0) } ?? self.help
    }
    for row in [bar, trailing, graph, context, director, editor] {
      row.spacing = 4
      row.alignment = .center
      let fx = UIVisualEffectView(effect:SFDesignTokens.makeGlassEffect())
      fx.frame = row.bounds
      fx.autoresizingMask = [.flexibleWidth,.flexibleHeight]
      fx.layer.cornerRadius = 20
      fx.clipsToBounds = true
      fx.isUserInteractionEnabled = false
      row.insertSubview(fx,at:0)
      row.layer.shadowColor = UIColor.black.cgColor
      row.layer.shadowRadius = 12
      row.layer.shadowOpacity = 0.08
      row.layer.cornerRadius = 16
      row.isLayoutMarginsRelativeArrangement = true
      row.layoutMargins = UIEdgeInsets(top: 4, left: 7, bottom: 4, right: 7)
      view.addSubview(row)
    }
    hint.font = .systemFont(ofSize: 13, weight: .medium)
    hint.textColor = .secondaryLabel
    hint.textAlignment = .center
    hint.adjustsFontSizeToFitWidth = true
    view.addSubview(hint)
    editor.axis = .vertical
    editor.alignment = .fill
    editor.isHidden = true
    input.borderStyle = .roundedRect
    input.autocapitalizationType = .none
    input.autocorrectionType = .no
    input.smartDashesType = .no
    input.smartQuotesType = .no
    input.delegate = self
    input.placeholder = "输入算式，或点选画布中的图元"
    input.addTarget(self, action: #selector(validateExpression), for: .editingChanged)
    preview.font = .systemFont(ofSize: 14, weight: .medium)
    preview.adjustsFontSizeToFitWidth = true
  }

  private var help: String { "拖动红点 P  ·  点选图元组合算式  ·  按 = 自由编辑" }

  override func viewWillAppear(_ animated: Bool) {
    super.viewWillAppear(animated)
    reload()
    #if DEBUG
      let env = ProcessInfo.processInfo.environment
      if let check = env["MATH_GEOMETRY_CHECK"], check != "0" {
        if check == "roundtrip" {
          exerciseNativeSession()
          return
        }
        let tri = check == "triangle"
        doc = GeometryDocument(triangle: tri, t: tri ? 0.36 : 0.38)
        doc.main = tri ? "PE+PF" : "k*PA+√2/2*PB"
        doc.compare = tri ? "k*PB+PC" : "(PA+PB)/PD"
        doc.cards = [
          GeometryCard(expr: doc.compare, y: 34, symbolic: true),
          GeometryCard(expr: doc.main, y: 157),
        ]
        refresh(end: false)
        if check == "editor" { edit("PA+k*PB") }
      }
    #endif
  }

  #if DEBUG
    // Drives the same edit and director actions as the UI, then reopens the bytes.
    private func exerciseNativeSession() {
      command("director_set_mode", ["mode": "author"])
      command("set_draw_layer", ["layer": "construction"])
      edit("PA+PB")
      submitExpression()
      precondition(doc.cards.first?.sketch == true)
      command("set_draw_layer", ["layer": "formal"])
      doc.main = "PA+PB"
      doc.compare = "PD"
      refresh()
      command("director_capture_next")
      doc.t = 0.72
      doc.params["k"] = 0.5
      doc.main = "PA+k*PB"
      doc.compare = "(PA+PB)/PD"
      add(doc.main)
      command("set_construction_vis", ["vis": "ghost"])
      command("director_set_mode", ["mode": "present"])
      refresh(driver: "graph", drag: [0.18, 0])
      precondition(state["dirty"] as? Bool == true)
      command("director_restore_beat")
      precondition(abs(doc.t - 0.72) < 0.0001)
      guard let bytes = session.snapshot(), session.apply(11, data: bytes) else {
        preconditionFailure("sfgraph reopen failed")
      }
      command("director_set", ["enabled": true, "beat": 0])
      precondition(doc.cards.count == 1 && doc.main == "PA+PB")
      command("director_step", ["delta": 1])
      precondition(doc.cards.count == 2 && visibility == "ghost" && doc.compare == "(PA+PB)/PD")
      precondition(data.results[doc.compare]?.constant == true)
      hint.text = "工程重开验证通过 · 第 2 镜"
    }
  #endif

  override func viewDidDisappear(_ animated: Bool) {
    super.viewDidDisappear(animated)
    stopAnimation()
  }

  private func reload() {
    stopAnimation()
    state = session.exec(["action": "geometry_state"]) ?? [:]
    doc = GeometryDocument()
    if let obj = state["document"] as? Fields,
      let bytes = try? JSONSerialization.data(withJSONObject: obj),
      let loaded = try? JSONDecoder().decode(GeometryDocument.self, from: bytes)
    {
      doc = loaded
    }
    doc.split = min(0.60, max(0.28, doc.split))
    doc.ranges = doc.ranges.filter {
      $0.value.count == 2 && $0.value[0] < $0.value[1] && $0.value.allSatisfy { abs($0) <= 1e6 }
    }
    doc.cards = Array(doc.cards.prefix(100)).filter { $0.expr.count <= 256 }
    doc.params = doc.params.filter { abs($0.value) <= 1e6 }
    saved = doc
    undoStack.removeAll()
    redoStack.removeAll()
    surface.clearTrace()
    closeEditor()
    clearSelection()
    hint.text = help
    refresh(end: false)
    saved = doc
    rebuild()
  }

  @discardableResult private func commit(history: Bool = true) -> Bool {
    guard doc != saved else { return true }
    guard let bytes = try? JSONEncoder().encode(doc),
      let obj = try? JSONSerialization.jsonObject(with: bytes),
      let res = session.exec(["action": "geometry_commit", "document": obj]),
      res["ok"] as? Bool == true
    else {
      doc = saved
      refresh(end: false)
      hint.text = "未能保存更改，请检查工程大小与联动参数"
      return false
    }
    if history {
      undoStack.append(saved)
      if undoStack.count > 64 { undoStack.removeFirst() }
      redoStack.removeAll()
    }
    saved = doc
    if mode == "present" { state["dirty"] = true }
    return true
  }

  private func command(_ action: String, _ extra: Fields = [:]) {
    guard commit() else { return }
    var payload = extra
    payload["action"] = action
    guard let res = session.exec(payload), res["ok"] as? Bool == true else {
      hint.text = "分镜操作未完成"
      return
    }
    reload()
  }

  private func request(
    _ expressions: [String], samples: Int = 0, driver: String = "", drag: [Double] = [],
    discover: Bool = false
  ) -> Fields {
    let req: Fields = [
      "action": "geometry_frame", "exprs": expressions, "samples": samples,
      "triangle": doc.triangle, "t": doc.t, "radius": doc.radius, "half": doc.half,
      "vertices": doc.vertices, "params": doc.params, "driver": driver, "drag": drag,
      "targets": (driver == "P" || driver == "graph")
        ? expressions.flatMap { data.results[$0]?.critical ?? [] } : [],
      "discover": discover,
    ]
    return session.exec(req) ?? [:]
  }
  private func evaluate(_ text: String) -> GeometryResult? {
    guard let row = (request([text])["results"] as? [Fields])?.first else { return nil }
    return GeometryResult(row)
  }
  private func refresh(end: Bool = true, driver: String = "", drag: [Double] = []) {
    var expressions = doc.cards.map(\.expr)
    for e in [doc.main, doc.compare] where !e.isEmpty && !expressions.contains(e) {
      expressions.append(e)
    }
    let moving = driver == "P" || driver == "graph" || driver == "split"
    let result = request(
      expressions, samples: expressions.isEmpty || moving ? 0 : (end ? 201 : 65), driver: driver,
      drag: drag)
    guard let rows = result["results"] as? [Fields],
      let points = result["points"] as? [String: [Double]]
    else {
      hint.text = result["error"] as? String ?? "计算未完成"
      return
    }
    doc.vertices = result["vertices"] as? [String: [Double]] ?? doc.vertices
    doc.radius = result["radius"] as? Double ?? doc.radius
    doc.half = result["half"] as? Double ?? doc.half
    doc.t = result["t"] as? Double ?? doc.t
    data.points = points
    data.metrics = result["metrics"] as? [String: Double] ?? [:]
    var results: [String: GeometryResult] = [:]
    for (key, row) in zip(expressions, rows) {
      var r = GeometryResult(row)
      if moving && r.ys.isEmpty, let old = data.results[key] {
        r.ys = old.ys
        r.lo = old.lo
        r.hi = old.hi
        r.critical = old.critical
        r.extrema = old.extrema
        r.constant = old.constant
        r.clipped = old.clipped
      }
      results[key] = r
    }
    data.results = results
    if end && (doc.cards.count > 100 || doc.cards.contains(where: { $0.expr.count > 256 })) {
      doc = saved
      refresh(end: false)
      hint.text = "最多 100 个算式，每个算式最多 256 字符"
      return
    }
    if end && !commit() { return }
    if surface.model.params != doc.params || surface.model.vertices != doc.vertices
      || surface.model.half != doc.half || surface.model.radius != doc.radius
    {
      surface.clearTrace()
    }
    surface.model = doc
    surface.frameData = data
    surface.visibility = visibility
    surface.selection = chosen
    surface.setNeedsDisplay()
    formulas.render(doc, data, visibility: visibility)
    let target = (driver == "P" || driver == "graph")
      && results.values.contains { $0.critical.contains(doc.t) }
    if target && snapped != doc.t {
      if SMDisplayPreferences.haptics() { UIImpactFeedbackGenerator(style: .medium).impactOccurred() }
      for (i, card) in doc.cards.enumerated() {
        if let e = results[card.expr]?.extrema.first(where: { $0.count == 3 && $0[0] == doc.t }) {
          formulas.showExtremum(i, minimum: e[2] < 0)
        }
      }
    }
    snapped = target && !end ? doc.t : nil
    if end || bar.arrangedSubviews.isEmpty { rebuild() }
    if !editor.isHidden { validateExpression() }
    view.setNeedsLayout()
  }

  override func viewDidLayoutSubviews() {
    super.viewDidLayoutSubviews()
    let b = view.safeAreaLayoutGuide.layoutFrame
    let w = b.width
    let top = b.minY + 6
    let leftWidth = min(254,w*0.46)
    bar.frame = CGRect(x:b.minX+12,y:top,width:leftWidth,height:44)
    trailing.frame = CGRect(x:b.maxX-leftWidth-12,y:top,width:leftWidth,height:44)
    bar.isHidden = mode == "present"
    trailing.isHidden = mode == "present"
    formulas.isUserInteractionEnabled = mode != "present"
    surface.frame = CGRect(x: b.minX, y: top + 50, width: w, height: max(1, b.height - 121))
    let right = graphOpen ? w * doc.split : 0
    let left = max(1, w - right)
    formulas.frame = CGRect(
      x: b.minX, y: surface.frame.minY, width: left, height: surface.bounds.height)
    graph.frame = CGRect(
      x: b.maxX - right + 4, y: surface.frame.minY + 2, width: max(1, right - 8), height: 40)
    func center(_ row: UIStackView, y: CGFloat) {
      let size = row.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize)
      let width = min(w - 12, size.width)
      row.frame = CGRect(x: b.midX - width / 2, y: y, width: width, height: 44)
    }
    center(director, y: b.maxY - 51)
    center(context, y: surface.frame.maxY - 51)
    hint.frame = CGRect(x: b.minX + 5, y: surface.frame.maxY - 38, width: w - 10, height: 26)
    hint.isHidden = !context.isHidden || !editor.isHidden
    let ew = min(720, w - 20)
    editor.frame = CGRect(x: b.midX - ew / 2, y: top + 50, width: ew, height: 162)
  }

  private typealias Action = (FreeGeometryController) -> Void
  private func button(_ text: String, _ action: @escaping Action) -> UIButton {
    var cfg = UIButton.Configuration.plain()
    cfg.title = text
    cfg.contentInsets = NSDirectionalEdgeInsets(top: 6, leading: 7, bottom: 6, trailing: 7)
    cfg.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { attr in
      var a = attr
      a.font = .systemFont(ofSize: 14, weight: .semibold)
      return a
    }
    let b = UIButton(
      configuration: cfg,
      primaryAction: UIAction(title: text) { [weak self] _ in
        if let self { action(self) }
      })
    b.titleLabel?.numberOfLines = 1
    b.titleLabel?.adjustsFontSizeToFitWidth = true
    b.accessibilityLabel = text
    return b
  }

  private func item(_ title: String, selected: Bool = false, _ action: @escaping Action) -> UIAction
  {
    UIAction(title: title, state: selected ? .on : .off) { [weak self] _ in
      if let self { action(self) }
    }
  }
  private func menu(_ label: String, _ children: [UIMenuElement]) -> UIButton {
    let b = button(label) { _ in }
    b.menu = UIMenu(children: children)
    b.showsMenuAsPrimaryAction = true
    return b
  }
  private func clear(_ row: UIStackView) {
    row.arrangedSubviews.forEach { $0.removeFromSuperview() }
  }

  private func rebuild() {
    clear(bar)
    bar.addArrangedSubview(
      button("‹ 返回") { me in
        me.stopAnimation()
        if me.commit() { me.didClose() }
      })
    bar.addArrangedSubview(
      menu(
        doc.triangle ? "动点三角形 ⌄" : "圆内接动点 ⌄",
        [
          item("圆内接动点 · 托勒密与鸡爪模型", selected: !doc.triangle) { $0.reset(false) },
          item("动点三角形 · 胡不归与费马最值", selected: doc.triangle) { $0.reset(true) },
        ]))
    clear(trailing)
    let undo = button("↶") { $0.history(false) }
    let redo = button("↷") { $0.history(true) }
    undo.accessibilityLabel = "撤销"
    redo.accessibilityLabel = "重做"
    undo.isEnabled = !undoStack.isEmpty
    redo.isEnabled = !redoStack.isEmpty
    trailing.addArrangedSubview(undo)
    trailing.addArrangedSubview(redo)
    let layers = [
      item("正式层", selected: !sketch) { $0.command("set_draw_layer", ["layer": "formal"]) },
      item("草图层", selected: sketch) { $0.command("set_draw_layer", ["layer": "construction"]) },
    ]
    let vis = [("可见", "visible"), ("淡化", "ghost"), ("隐藏", "hidden")].map { title, v in
      item("草图" + title, selected: visibility == v) {
        $0.command("set_construction_vis", ["vis": v])
      }
    }
    let elements = tokens.map { key in
      item(key, selected: doc.sketch.contains(key)) { $0.toggleLayer(key) }
    }
    bar.addArrangedSubview(
      menu(
        sketch ? "草图 ⌄" : "正式 ⌄",
        [
          UIMenu(options: .displayInline, children: layers),
          UIMenu(options: .displayInline, children: vis),
          UIMenu(title: "设为草图图元", children: elements),
        ]))
    trailing.addArrangedSubview(button("＝ 新算式") { $0.edit("") })
    let drivers = state["drivers"] as? [Fields] ?? []
    var links = [
      item("独立动点", selected: doc.link.isEmpty) { me in
        me.doc.link = ""
        me.refresh()
      }
    ]
    for d in drivers {
      guard let id = d["id"] as? String, let t = d["t"] as? Double else { continue }
      links.append(
        item("联动画板动点 " + (d["name"] as? String ?? id), selected: doc.link == id) { me in
          me.doc.t = t
          me.doc.link = id
          me.refresh()
        })
    }
    links.append(
      item("同步画板同名参数", selected: doc.syncParams) { me in
        me.doc.syncParams.toggle()
        if me.doc.syncParams, let values = me.state["params"] as? [String: Double] {
          for (k, v) in values where me.doc.params[k] != nil { me.doc.params[k] = v }
        }
        me.refresh()
      })
    var more: [UIMenuElement] = [
      item("发现定值") { $0.discover() },
      UIMenu(title: "画板联动", children: links),
      UIMenu(title: "选择图元", children: tokens.map { k in item(k) { $0.pick(k) } }),
    ]
    if doc.triangle { more.append(item("平滑变为等边三角形") { $0.animateTriangle() }) }
    more.append(item("重置当前场景") { $0.reset($0.doc.triangle) })
    trailing.addArrangedSubview(menu("•••", more))
    clear(graph)
    graph.isHidden = !graphOpen
    if graphOpen {
      graph.addArrangedSubview(
        button(doc.trace ? "探究描迹" : "幽灵全图") { me in
          me.doc.trace.toggle()
          me.refresh()
        })
      var options = [
        item("取消对比") { me in
          me.doc.compare = ""
          me.refresh()
        }
      ]
      var seen = Set([doc.main])
      for value in tokens + doc.cards.map(\.expr) where seen.insert(value).inserted {
        options.append(
          item(value, selected: value == doc.compare) { me in
            me.doc.compare = value
            me.refresh()
          })
      }
      graph.addArrangedSubview(menu(doc.compare.isEmpty ? "＋ 对比" : doc.compare, options))
      graph.addArrangedSubview(
        button("✕") { me in
          me.doc.main = ""
          me.doc.compare = ""
          me.refresh()
        })
    }
    clear(director)
    let modes = [("关闭分镜", "off"), ("边画边导", "author"), ("演播", "present")]
    director.addArrangedSubview(
      menu(
        mode == "off" ? "分镜 · 开始录制 ⌄" : (mode == "author" ? "● 录制" : "▶ 演播"),
        modes.map { title, value in
          item(title, selected: mode == value) { $0.command("director_set_mode", ["mode": value]) }
        }))
    if mode != "off" && count > 0 {
      let prev = button("‹") { $0.command("director_step", ["delta": -1]) }
      prev.isEnabled = beat > 0
      director.addArrangedSubview(prev)
      director.addArrangedSubview(
        menu(
          "第 \(beat+1) / \(count) 镜",
          (0..<count).map { i in
            item("第 \(i+1) 镜", selected: i == beat) { $0.command("director_set", ["beat": i]) }
          }))
      let next = button("›") { $0.command("director_step", ["delta": 1]) }
      next.isEnabled = beat + 1 < count
      director.addArrangedSubview(next)
      if mode == "author" {
        let only = state["only"] as? Bool == true
        director.addArrangedSubview(
          button(only ? "✓ 仅本镜" : "仅本镜") {
            $0.command("director_set_only_this_beat", ["enabled": !only])
          })
        director.addArrangedSubview(button("＋ 新镜") { $0.command("director_capture_next") })
        director.addArrangedSubview(
          button("▶ 演播") { $0.command("director_set_mode", ["mode": "present"]) })
      } else {
        if state["dirty"] as? Bool == true {
          director.addArrangedSubview(button("↺ 复原本镜") { $0.command("director_restore_beat") })
        }
        director.addArrangedSubview(
          button("返回录制") { $0.command("director_set_mode", ["mode": "author"]) })
      }
    }
  }

  private func toggleLayer(_ key: String) {
    if doc.sketch.contains(key) {
      doc.sketch.removeAll { $0 == key }
    } else {
      doc.sketch.append(key)
    }
    clearSelection()
    refresh()
  }
  private func history(_ redo: Bool) {
    stopAnimation()
    if redo, let v = redoStack.popLast() {
      undoStack.append(saved)
      doc = v
    } else if !redo, let v = undoStack.popLast() {
      redoStack.append(saved)
      doc = v
    }
    closeEditor()
    clearSelection()
    if commit(history: false) { refresh(end: false); rebuild() }
  }
  private func reset(_ triangle: Bool) {
    stopAnimation()
    closeEditor()
    clearSelection()
    surface.clearTrace()
    doc = GeometryDocument(triangle: triangle, t: triangle ? 0.36 : 0.38)
    refresh()
  }
  private func animateTriangle() {
    stopAnimation()
    original = doc.vertices
    startTime = CACurrentMediaTime()
    animation = CADisplayLink(target: self, selector: #selector(animate))
    animation?.add(to: .main, forMode: .common)
  }
  private func stopAnimation() {
    animation?.invalidate()
    animation = nil
  }
  @objc private func animate() {
    let t = min(1, (CACurrentMediaTime() - startTime) / 0.36)
    let h = 3 * sqrt(3.0)
    for (name, v) in ["A": [0, h * 0.62], "B": [-3, -h * 0.38], "C": [3, -h * 0.38]] {
      guard let a = original[name], a.count == 2 else { continue }
      doc.vertices[name] = zip(a, v).map { x, y in y + (x - y) * pow(1 - t, 3) }
    }
    refresh(end: t >= 1, driver: "animation")
    if t >= 1 { stopAnimation() }
  }

  private func clearSelection() {
    context.isHidden = true
    chosen = []
    multi = false
    surface.selection = []
    surface.setNeedsDisplay()
  }
  private func pick(_ key: String) {
    guard mode != "present" else { return }
    guard !key.isEmpty else {
      clearSelection()
      return
    }
    if !editor.isHidden {
      insert(key)
      return
    }
    if multi {
      if let i = chosen.firstIndex(of: key) {
        chosen.remove(at: i)
      } else if chosen.count < 3 {
        chosen.append(key)
      }
    } else {
      chosen = [key]
    }
    guard let a = chosen.first else {
      clearSelection()
      return
    }
    surface.selection = chosen
    surface.setNeedsDisplay()
    clear(context)
    context.isHidden = false
    let text = chosen.joined(separator: "+")
    if chosen.count == 1 {
      let value = data.metrics[a].map { String(format: "%.3f", $0) } ?? "—"
      context.addArrangedSubview(button(a + " = " + value) { $0.add(a) })
      context.addArrangedSubview(button("显算式") { $0.add(a) })
      context.addArrangedSubview(
        button("绘函数") { me in
          me.doc.main = a
          me.doc.compare = ""
          me.clearSelection()
          me.refresh()
        })
      context.addArrangedSubview(
        button(multi ? "✓ 多选" : "＋ 多选") { me in
          me.multi.toggle()
          me.chosen = []
          me.pick(a)
        })
      context.addArrangedSubview(
        button(doc.sketch.contains(a) ? "转正式" : "转草图") { $0.toggleLayer(a) })
    } else {
      let b = chosen[1]
      var choices = [text]
      if chosen.count == 2 {
        choices += ["|" + a + "-" + b + "|", a + "/" + b, a + "*" + b, a + "²+" + b + "²"]
        if b.hasPrefix("S") { choices.append(b + "/" + a) }
      } else {
        choices.append("(" + a + "+" + b + ")/" + chosen[2])
      }
      for e in choices where evaluate(e)?.dim != "mixed" { context.addArrangedSubview(button(e) { $0.add(e) }) }
    }
    context.addArrangedSubview(button("自由编") { $0.edit(text) })
    context.addArrangedSubview(button("✕") { $0.clearSelection() })
    view.setNeedsLayout()
  }

  private func add(_ expr: String) {
    guard doc.cards.count < 100, let result = evaluate(expr), result.error == nil else {
      hint.text = "请检查表达式或移除多余算式"
      return
    }
    let y = 26.0 + 114.0 * Double(doc.cards.count % 5)
    doc.cards.append(
      GeometryCard(
        expr: expr, y: y, sketch: sketch,
        temporary: mode == "author" && state["only"] as? Bool == true))
    clearSelection()
    refresh()
  }

  private func discover() {
    clearSelection()
    let values = request([], discover: true)["discoveries"] as? [String: String] ?? [:]
    clear(context)
    context.isHidden = false
    let label = UILabel()
    label.text = values.isEmpty ? "未发现定值" : "定值候选"
    label.font = .systemFont(ofSize: 13, weight: .medium)
    context.addArrangedSubview(label)
    for key in values.keys.sorted() {
      context.addArrangedSubview(button(key + " ≈ " + (values[key] ?? "")) { $0.add(key) })
    }
    context.addArrangedSubview(button("✕") { $0.clearSelection() })
    view.setNeedsLayout()
  }

  private func scroller(_ choices: [String], replace: Bool = false) -> UIScrollView {
    let scroll = UIScrollView()
    scroll.showsHorizontalScrollIndicator = false
    let row = UIStackView()
    row.translatesAutoresizingMaskIntoConstraints = false
    for value in choices {
      row.addArrangedSubview(
        button(value) { me in
          if replace {
            me.input.text = value
            me.validateExpression()
          } else {
            me.insert(value)
          }
        })
    }
    scroll.addSubview(row)
    NSLayoutConstraint.activate([
      row.leadingAnchor.constraint(equalTo: scroll.contentLayoutGuide.leadingAnchor),
      row.trailingAnchor.constraint(equalTo: scroll.contentLayoutGuide.trailingAnchor),
      row.topAnchor.constraint(equalTo: scroll.contentLayoutGuide.topAnchor),
      row.bottomAnchor.constraint(equalTo: scroll.contentLayoutGuide.bottomAnchor),
      row.heightAnchor.constraint(equalTo: scroll.frameLayoutGuide.heightAnchor),
      scroll.heightAnchor.constraint(equalToConstant: 31),
    ])
    return scroll
  }

  private func edit(_ text: String, index: Int? = nil) {
    clearSelection()
    clear(editor)
    editingIndex = index
    input.text = text
    let controls = UIStackView(arrangedSubviews: [
      input, button("确认") { $0.submitExpression() }, button("取消") { $0.closeEditor() },
    ])
    controls.spacing = 4
    input.setContentHuggingPriority(.defaultLow, for: .horizontal)
    input.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    controls.arrangedSubviews.dropFirst().forEach {
      $0.widthAnchor.constraint(equalToConstant: 58).isActive = true
    }
    editor.addArrangedSubview(controls)
    editor.addArrangedSubview(preview)
    editor.addArrangedSubview(scroller(tokens + ["+", "−", "×", "/", "(", ")"]))
    editor.addArrangedSubview(
      scroller(["√2/2", "√3/2", "√3", "π", "1/2", "²", "√()", "||", "k", "c", "a", "b", "m", "n"]))
    editor.addArrangedSubview(
      scroller(
        ["PA+k*PB", "PA/(PB+1)"]
          + (doc.triangle
            ? ["PA+(√2/2)*PB", "PE+PF-3√3"] : ["PA+PB-4", "PA*PB/(2*R*PH)", "(PA+PB)/PD"]),
        replace: true))
    editor.isHidden = false
    input.becomeFirstResponder()
    validateExpression()
    view.setNeedsLayout()
  }

  private func insert(_ token: String) {
    input.insertText(token)
    if ["√()", "||"].contains(token), let caret = input.selectedTextRange?.end,
      let inside = input.position(from: caret, offset: -1)
    {
      input.selectedTextRange = input.textRange(from: inside, to: inside)
    }
    validateExpression()
  }
  @objc private func validateExpression() {
    let text = input.text ?? ""
    let r = evaluate(text)
    preview.textColor = r?.error == nil ? .systemBlue : .systemOrange
    if text.isEmpty {
      preview.text = "可选择下方常数、模板或直接点选图形"
      return
    }
    let number = r?.value.map { String(format: "%.5g", $0) } ?? "未定义"
    let dim =
      ["mixed": "异量纲", "length": "长度", "area": "面积", "angle": "角度", "scalar": "标量"][r?.dim ?? ""]
      ?? (r?.dim ?? "")
    preview.text = r?.error ?? "\(text)  =  \(number)    \(dim)"
    let halves = text.components(separatedBy: "/")
    surface.highlights = tokens.filter { halves.first?.contains($0) == true }
    surface.denominator = tokens.filter { halves.dropFirst().joined().contains($0) }
  }
  private func closeEditor() {
    input.resignFirstResponder()
    editingIndex = nil
    editor.isHidden = true
    surface.highlights = []
    surface.denominator = []
    view.setNeedsLayout()
  }
  private func submitExpression() {
    let expr = (input.text ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
    guard let result = evaluate(expr), result.error == nil else {
      validateExpression()
      return
    }
    let i = editingIndex
    closeEditor()
    if let i, doc.cards.indices.contains(i) {
      let old = doc.cards[i].expr
      if doc.main == old { doc.main = expr }
      if doc.compare == old { doc.compare = expr }
      doc.cards[i].expr = expr
      refresh()
    } else {
      add(expr)
    }
  }
  func textFieldShouldReturn(_ textField: UITextField) -> Bool {
    submitExpression()
    return true
  }
  override var keyCommands: [UIKeyCommand]? {
    var keys = [
      UIKeyCommand(input: UIKeyCommand.inputEscape, modifierFlags: [], action: #selector(escape))
    ]
    if !input.isFirstResponder {
      keys.append(UIKeyCommand(input: "=", modifierFlags: [], action: #selector(newExpression)))
    }
    return keys
  }
  @objc private func escape() {
    closeEditor()
    clearSelection()
  }
  @objc private func newExpression() { edit("") }
}
