import CSampiMathCore
import UIKit

enum LessonExport {
  static func render(_ data: Data, size: CGSize, center: CGPoint, zoom: Double, count: Int)
    -> [URL]?
  {
    let session = MathSession()
    guard size.width > 0, size.height > 0, session.apply(11, data: data) else { return nil }
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    let pdf = dir.appendingPathComponent("SampiMath.pdf")
    var files = [pdf]
    let rect = CGRect(origin: .zero, size: size)
    do {
      try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
      var failed = false
      try UIGraphicsPDFRenderer(bounds: rect).writePDF(to: pdf) { renderer in
        for i in 0..<count {
          renderer.beginPage()
          let svg = dir.appendingPathComponent("SampiMath-\(i+1).svg")
          guard
            session.exec(["action": "director_set", "enabled": true, "beat": i])?["ok"] as? Bool
              == true,
            session.exec(["action": "set_construction_vis", "vis": "hidden"])?["ok"] as? Bool
              == true,
            let page = draw(session, renderer.cgContext, rect, center, zoom, i),
            (try? Data(page.utf8).write(to: svg)) != nil
          else {
            failed = true
            break
          }
          files.append(svg)
        }
      }
      if failed { throw CocoaError(.fileWriteUnknown) }
      return files
    } catch {
      try? FileManager.default.removeItem(at: dir)
      return nil
    }
  }

  private static func draw(
    _ session: MathSession, _ ctx: CGContext, _ rect: CGRect, _ center: CGPoint, _ zoom: Double,
    _ beat: Int
  ) -> String? {
    let w = rect.width
    let h = rect.height
    var svg =
      "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 \(w) \(h)' stroke-linecap='round'><rect width='100%' height='100%' fill='white'/>"
    func rgb(_ r: Float, _ g: Float, _ b: Float) -> String {
      String(format: "#%02X%02X%02X", Int(r * 255), Int(g * 255), Int(b * 255))
    }
    func sample<T>(_ blank: T, _ fill: (UnsafeMutablePointer<T>?, UInt32) -> Int32) -> [T]? {
      var buffer = Array(repeating: blank, count: 16384)
      for _ in 0..<2 {
        let n = buffer.withUnsafeMutableBufferPointer {
          Int(fill($0.baseAddress, UInt32($0.count)))
        }
        if n >= 0 && n <= buffer.count { return Array(buffer.prefix(n)) }
        guard n < -1, n >= -500000 else { return nil }
        buffer = Array(repeating: blank, count: -n)
      }
      return nil
    }
    guard
      let fills = sample(
        SFMathFillVertex(), { sf_math_fills(session.id, w, h, center.x, center.y, zoom, $0, $1) }),
      let lines = sample(
        SFMathStroke(),
        { sf_math_frame(session.id, w, h, center.x, center.y, zoom, 0, 0, 0, $0, $1) })
    else { return nil }
    ctx.setFillColor(UIColor.white.cgColor)
    ctx.fill(rect)
    for i in stride(from: 0, to: fills.count - 2, by: 3) {
      let c = fills[i].color
      ctx.setFillColor(
        red: CGFloat(c.x), green: CGFloat(c.y), blue: CGFloat(c.z), alpha: CGFloat(c.w))
      var pts = ""
      for j in i...i + 2 {
        let p = fills[j].pos
        let q = CGPoint(x: CGFloat(p.x), y: CGFloat(p.y))
        if j == i { ctx.move(to: q) } else { ctx.addLine(to: q) }
        pts += "\(p.x),\(p.y) "
      }
      ctx.fillPath()
      svg += "<polygon points='\(pts)' fill='\(rgb(c.x,c.y,c.z))' opacity='\(c.w)'/>"
    }
    ctx.setLineCap(.round)
    for line in lines {
      let a = line.endpoints
      let c = line.style
      if c.w < 0 { continue } // Interaction halos are omitted from handouts.
      let p = CGPoint(x: CGFloat(a.x), y: CGFloat(a.y))
      let q = CGPoint(x: CGFloat(a.z), y: CGFloat(a.w))
      let width = p == q ? c.w * 2 : min(2, c.w * 2)
      ctx.setStrokeColor(red: CGFloat(c.x), green: CGFloat(c.y), blue: CGFloat(c.z), alpha: 1)
      ctx.setLineWidth(CGFloat(width))
      ctx.move(to: p)
      ctx.addLine(to: q)
      ctx.strokePath()
      svg +=
        "<path d='M\(a.x) \(a.y)L\(a.z) \(a.w)' stroke='\(rgb(c.x,c.y,c.z))' stroke-width='\(width)'/>"
    }
    let bytes = sf_math_labels(session.id, w, h, center.x, center.y, zoom)
    defer { sf_bytes_free(bytes) }
    var labels = [BoardFields]()
    if let ptr = bytes.ptr {
      labels =
        (try? JSONSerialization.jsonObject(with: Data(bytes: ptr, count: bytes.len))
          as? [BoardFields]) ?? []
    }
    if let state = session.state(view: [-5, 5, 5, -5]),
      let cards = state["pinnedFormulas"] as? [BoardFields]
    {
      let beats = (state["director"] as? BoardFields)?["beats"] as? [BoardFields] ?? []
      let ids = beats.indices.contains(beat) ? beats[beat]["pinnedFormulaIds"] as? [String] : nil
      for c in cards
      where c["sketch"] as? Bool != true && ids?.contains(c["id"] as? String ?? "") != false {
        var label = c
        label["text"] = c["expr"]
        label["size"] = 20.0
        labels.append(label)
      }
    }
    var occupied = [CGRect]()
    for label in labels {
      guard let text = label["text"] as? String, let x = label["x"] as? Double,
        let y = label["y"] as? Double
      else { continue }
      let size = label["size"] as? Double ?? 14
      let font = UIFont.systemFont(ofSize: size, weight: .medium)
      var box = CGRect(
        origin: CGPoint(x: x, y: y), size: (text as NSString).size(withAttributes: [.font: font]))
      box.origin.x = max(4, min(w - box.width - 4, x))
      box.origin.y = max(4, min(h - box.height - 4, y))
      // Sorted lower edges let each pass advance monotonically past collisions.
      let originalY = box.minY
      for pass in 0..<2 {
        if pass == 1 { box.origin.y = 4 }
        for other in occupied {
          if other.minY >= box.maxY { break }
          if other.intersects(box) { box.origin.y = other.maxY + 3 }
        }
        if box.maxY <= h - 4 { break }
        box.origin.y = originalY
      }
      let padded = box.insetBy(dx: -2, dy: -2)
      let insertion = occupied.firstIndex { $0.minY > padded.minY } ?? occupied.endIndex
      occupied.insert(padded, at: insertion)
      let candidate = label["color"] as? String ?? ""
      let valid = candidate.utf8.count == 7 && candidate.hasPrefix("#")
        && candidate.utf8.dropFirst().allSatisfy { (48...57).contains($0)
          || (65...70).contains($0) || (97...102).contains($0) }
      let color = valid ? candidate : "#1F2937"
      let ink = MathSVGIcon.colorFromHex(color)
      (text as NSString).draw(
        at: box.origin,
        withAttributes: [
          .font: font, .foregroundColor: ink, .strokeColor: UIColor.white, .strokeWidth: -9,
        ])
      (text as NSString).draw(at: box.origin, withAttributes: [.font: font, .foregroundColor: ink])
      let escaped = text.replacingOccurrences(of: "&", with: "&amp;").replacingOccurrences(
        of: "<", with: "&lt;"
      ).replacingOccurrences(of: ">", with: "&gt;")
        .replacingOccurrences(of: "'", with: "&apos;")
        .replacingOccurrences(of: "\"", with: "&quot;")
      svg +=
        "<text x='\(box.minX)' y='\(box.minY+font.ascender)' font-size='\(size)' fill='\(color)' stroke='white' stroke-width='3' paint-order='stroke'>\(escaped)</text>"
    }
    return svg + "</svg>"
  }
}
