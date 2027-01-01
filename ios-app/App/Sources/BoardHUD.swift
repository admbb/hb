import UIKit
import CSampiMathCore

typealias BoardFields = [String: Any]

@MainActor final class BoardHUD {
  private weak var session: MathSession?
  private weak var overlay: GeometryFormulas?
  private weak var scan: BoardScan?
  private var ids = [Int]()
  private var tokens = [String]()
  private var dims = [String]()
  private var values = [Double]()
  private var originals = [BoardFields]()
  private var visibility = "visible"
  private var binding = MetricBinding([])
  private var live = [Double]()
  private var badge = 0
  private var driver: Int?
  private var parsed = [String: BoardFields]()
  private var ranges = [String: (Double, Double, Double, Double)]()
  private(set) var doc = GeometryDocument()
  var commit: (([BoardFields]) -> Void)?
  var graph: ((String) -> Void)?
  var redraw: (() -> Void)?

  func install(_ session: MathSession, _ overlay: GeometryFormulas, _ scan: BoardScan) {
    self.session = session
    self.overlay = overlay
    self.scan = scan
    overlay.onChange = { [weak self] d, end in self?.change(d, end) }
    overlay.evaluateConstant = { [weak self] in self?.evaluate($0)["value"] as? Double }
    overlay.onFraction = { [weak self] expr in
      guard let self else { return }
      let parts = expr.map(self.metadata) ?? [:]
      @MainActor func keys(_ field: String) -> [String] {
        (parts[field] as? [String] ?? []).compactMap { t in
          self.tokens.firstIndex(of: t).map { "n\(self.ids[$0])" }
        }
      }
      session.exec([
        "action": "highlight", "numerator": keys("numTokens"), "denominator": keys("denTokens"),
      ])
      self.redraw?()
    }
    scan.resample = { [weak self] in self?.refresh(fast: false) }
  }

  func sync(
    _ nodes: [BoardFields], _ cards: [BoardFields], visible: [String]?, vis: String,
    parameters: [String: Double]
  ) {
    let oldNames = tokens
    let oldParams = doc.params
    originals = cards
    visibility = vis
    ids = []
    tokens = []
    dims = []
    values = []
    parsed.removeAll(keepingCapacity: true)
    driver = nil
    binding = MetricBinding(nodes)
    ids = binding.ids
    tokens = binding.tokens
    dims = binding.dims
    values = binding.values
    driver = binding.driver
    doc.params = GeometryDocument().params.merging(parameters) { _, v in v }
    doc.cards = cards.compactMap { row in
      guard let id = row["id"] as? String, let expr = row["expr"] as? String,
        visible?.contains(id) != false
      else { return nil }
      if let pv = row["paramVals"] as? [String: Double] { doc.params.merge(pv) { _, v in v } }
      return GeometryCard(
        id: id, expr: expr, x: row["x"] as? Double ?? 20,
        y: max(0, (row["y"] as? Double ?? 96) - 72),
        large: row["scale"] as? String != "M", symbolic: row["showExact"] as? Bool ?? false,
        sketch: row["sketch"] as? Bool ?? false, temporary: row["temporary"] as? Bool ?? false)
    }
    if oldNames != tokens || oldParams != doc.params { ranges.removeAll() }
    ranges = ranges.filter { entry in doc.cards.contains { $0.expr == entry.key } }
    if driver == nil { scan?.close() }
    doc.main = scan?.main ?? ""
    doc.compare = scan?.compare ?? ""
    if let session {
      live = binding.bind(session, expressions: doc.cards.map(\.expr), params: doc.params, snap: true)
      badge = 0
    }
    scan?.choices = Array(Set(tokens + doc.cards.map(\.expr))).sorted()
    refresh(fast: false)
  }

  func token(_ key: String) -> String? {
    guard key.hasPrefix("n"), let i = Int(key.dropFirst()), let k = ids.firstIndex(of: i) else {
      return nil
    }
    return tokens[k]
  }

  func read(_ name: String) -> String {
    guard let i = tokens.firstIndex(of: name) else { return name }
    return name + " = " + SMDisplayPreferences.number(values[i])
  }

  private func source(_ text: String) -> String { binding.source(text) }

  func metadata(_ expr: String) -> BoardFields {
    if let cached = parsed[expr] { return cached }
    let result = json([
      "action": "parse_dyn_expr", "expr": source(expr), "tokenNamesCsv": tokens.joined(separator: ","),
      "tokenDimsCsv": dims.joined(separator: ","),
    ])
    parsed[expr] = result
    return result
  }

  private func json(_ input: BoardFields) -> BoardFields {
    guard let raw = session?.exec(input)?["result"] as? String,
      let row = try? JSONSerialization.jsonObject(with: Data(raw.utf8)) as? BoardFields
    else { return [:] }
    return row
  }

  private var base: BoardFields {
    let keys = doc.params.keys.sorted()
    return [
      "tokenNamesCsv": tokens.joined(separator: ","), "tokenVals": values,
      "paramNamesCsv": keys.joined(separator: ","), "paramVals": keys.map { doc.params[$0] ?? 1 },
    ]
  }

  func evaluate(_ expr: String) -> BoardFields {
    session?.exec(base.merging(["action": "eval_dyn_expr", "expr": source(expr)]) { _, v in v }) ?? [:]
  }

  func resetTracking() { ranges.removeAll() }

  private func change(_ next: GeometryDocument, _ end: Bool) {
    let old = doc
    if old.params != next.params { ranges.removeAll() }
    if next.main != old.main && next.cards == old.cards && next.params == old.params {
      graph?(next.main)
      return
    }
    if next.main != old.main { graph?(next.main) }
    doc = next
    if !end {
      if old.params != next.params, let session {
        live = binding.bind(session, expressions: doc.cards.map(\.expr), params: doc.params, snap: false)
      }
      refresh(fast: true)
      return
    }
    let previous = Set(old.cards.compactMap(\.id))
    var rows = originals.filter { !previous.contains($0["id"] as? String ?? "") }
    for c in next.cards {
      let params = metadata(c.expr)["params"] as? [String] ?? []
      let pv = next.params.filter { params.contains($0.key) }
      let oldScale = originals.first { ($0["id"] as? String) == c.id }?["scale"] as? String
      let row: BoardFields = [
        "id": c.id ?? UUID().uuidString, "expr": c.expr, "x": c.x, "y": c.y + 72,
        "scale": c.large ? (oldScale == "XL" ? "XL" : "L") : "M", "showExact": c.symbolic,
        "paramVals": pv,
        "sketch": c.sketch, "temporary": c.temporary,
      ]
      rows.append(row)
    }
    commit?(rows)
  }

  func plot(_ expr: String) -> Bool {
    guard let scan, driver != nil else { return false }
    scan.main = expr
    scan.compare = ""
    scan.reset()
    doc.main = expr
    refresh(fast: false)
    return true
  }

  func refresh(fast: Bool) {
    guard let scan else { return }
    if doc.cards.isEmpty && !scan.open {
      if !fast { overlay?.render(doc, GeometryFrame(), visibility: visibility) }
      return
    }
    let sampled = fast && session.map { binding.read($0, into: &live) } == true
    if sampled {
      for k in values.indices { values[k] = live[2+k] }
    }
    var data = GeometryFrame()
    data.metrics = Dictionary(uniqueKeysWithValues: zip(tokens, values))
    var active = [String]()
    for expr in [scan.main, scan.compare] where !expr.isEmpty { active.append(expr) }
    for card in doc.cards where !active.contains(card.expr) { active.append(card.expr) }
    var t: Double? = sampled && live[0].isFinite ? live[0] : nil
    if let driver, scan.open, !active.isEmpty, values.allSatisfy(\.isFinite) {
      var req = base
      req["action"] = "sweep_dyn_exprs"
      req["driverIdx"] = driver
      req["tokenNodeIds"] = ids
      req["steps"] = fast ? 63 : 200
      req["exprsSep"] = active.map(source).joined(separator: "\n")
      req["xExpr"] = source(scan.horizontal)
      let sweep = json(req)
      if let lo = sweep["lo"] as? Double, let hi = sweep["hi"] as? Double, hi > lo,
        let x = sweep["currentT"] as? Double
      {
        t = (x - lo) / (hi - lo)
      }
      if scan.open {
        scan.display(
          sweep, dimensions: active.prefix(2).map { metadata($0)["dim"] as? String ?? "" })
      }
    }
    for (i,card) in doc.cards.enumerated() {
      let expr = card.expr
      var result = GeometryResult()
      if sampled && !card.symbolic {
        let value = live[2 + values.count + i]
        result.value = value.isFinite ? value : nil
      } else if values.allSatisfy(\.isFinite) {
        result = GeometryResult(evaluate(expr))
      }
      result.params = metadata(expr)["params"] as? [String] ?? []
      if let t, let value = result.value {
        let r = ranges[expr] ?? (t, t, value, value)
        let span = (min(r.0, t), max(r.1, t), min(r.2, value), max(r.3, value))
        ranges[expr] = span
        result.constant = span.1 - span.0 > 0.15 && span.3 - span.2 < 1e-4
      } else {
        ranges[expr] = nil
      }
      data.results[expr] = result
    }
    overlay?.render(doc, data, visibility: visibility)
    let next = sampled ? Int(live[1]) : 0
    if next != 0 && next != badge {
      if SMDisplayPreferences.haptics() { UIImpactFeedbackGenerator(style: .medium).impactOccurred() }
      overlay?.showExtremum(abs(next)-1, minimum: next < 0)
    }
    badge = next
  }
}

struct MetricBinding {
  var ids = [Int]()
  var tokens = [String]()
  var dims = [String]()
  var values = [Double]()
  var driver: Int?

  init(_ nodes: [BoardFields]) {
    for (i, n) in nodes.enumerated() {
      let kind = n["type"] as? String ?? ""
      if driver == nil && ["glider", "curvePoint"].contains(kind) { driver = i }
      guard let v = n["metric"] as? Double else { continue }
      var name = n["name"] as? String ?? ""
      if name.isEmpty || tokens.contains(name)
        || ["k", "a", "b", "c", "m", "n", "sin", "cos", "sqrt", "abs", "tan"].contains(name)
        || !name.allSatisfy({ $0.isLetter || $0.isNumber })
      {
        name = "L\(i+1)"
      }
      while tokens.contains(name) { name += "_" }
      ids.append(i)
      tokens.append(name)
      values.append(v)
      let area = n["isPoly"] as? Bool == true || kind.lowercased().contains("area")
      dims.append(
        area ? "area" : ["angle","lineAngle"].contains(kind) ? "angle" : kind == "slopeMark" ? "scalar" : "length")
    }
  }

  func bind(_ session: MathSession, expressions: [String], params: [String:Double], snap: Bool) -> [Double] {
    let keys = params.keys.sorted()
    let payload: BoardFields = [
      "action":"bind_measurements", "tokenNamesCsv":tokens.joined(separator:","),
      "tokenNodeIds":ids, "driverIdx":snap ? (driver ?? -1) : -1,
      "expressions":expressions.map(source), "paramNamesCsv":keys.joined(separator:","),
      "paramVals":keys.map { params[$0] ?? 1 }
    ]
    session.exec(payload)
    return Array(repeating: .nan, count: 2 + ids.count + expressions.count)
  }

  func read(_ session: MathSession, into buffer: inout [Double]) -> Bool {
    buffer.withUnsafeMutableBufferPointer {
      sf_math_measurements(session.id, $0.baseAddress, $0.count) == 1
    }
  }

  // Superscript digits are also Unicode identifier characters. Normalize before tokenization.
  func source(_ text: String) -> String {
    let normalized = text
      .replacingOccurrences(of: "²", with: "^2")
      .replacingOccurrences(of: "³", with: "^3")
    let reserved: Set<String> = ["sqrt", "abs", "sin", "cos", "tan", "pi", "PI", "e"]
    let tokenSet = Set(tokens)
    let paramChars: Set<Character> = ["k", "a", "b", "c", "m", "n"]
    var out = ""
    out.reserveCapacity(normalized.count + 4)
    let chars = Array(normalized)
    var i = 0
    while i < chars.count {
      let ch = chars[i]
      if ch.isLetter || ch == "_" {
        let start = i
        i += 1
        while i < chars.count && (chars[i].isLetter || chars[i].isNumber || chars[i] == "_" || chars[i] == "'" || chars[i] == "′" || ("₀"..."₉").contains(chars[i])) {
          i += 1
        }
        let word = String(chars[start..<i])
        if word.count >= 2,
          let first = word.first, paramChars.contains(first),
          !reserved.contains(word), !tokenSet.contains(word)
        {
          let rest = String(word.dropFirst())
          if tokenSet.contains(rest) {
            out.append(first)
            out.append("*")
            out.append(rest)
            continue
          }
        }
        out.append(word)
      } else {
        out.append(ch)
        i += 1
      }
    }
    return out
  }

}
