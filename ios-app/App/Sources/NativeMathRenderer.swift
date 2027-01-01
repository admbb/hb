  import UIKit
  import MetalKit
  import CSampiMathCore

  final class MathSession {
    let id = sf_math_create()
    deinit { sf_math_destroy(id) }
    var revision: UInt64 { sf_math_revision(id) }

    func apply(
      _ op: UInt32, _ a: CGPoint = .zero, _ b: CGPoint = .zero, radius: Double = 0.1,
      slot: Int32 = -1, data: Data = Data()
    ) -> Bool {
      guard data.count <= 2_097_152 else { return false }
      return data.withUnsafeBytes { raw in
        sf_math_apply(
          id, revision, op, slot, a.x, a.y, b.x, b.y, radius,
          raw.bindMemory(to: UInt8.self).baseAddress, UInt32(raw.count)) == 1
      }
    }

    func snapshot() -> Data? {
      let bytes = sf_math_save(id)
      defer { sf_bytes_free(bytes) }
      guard let p = bytes.ptr else { return nil }
      return Data(bytes: p, count: bytes.len)
    }

    @discardableResult
    func exec(_ payload: [String: Any]) -> [String: Any]? {
      guard let data = try? JSONSerialization.data(withJSONObject: payload),
        data.count <= 2_097_152
      else { return nil }
      let res = data.withUnsafeBytes { raw in
        sf_math_exec(id, revision, raw.bindMemory(to: UInt8.self).baseAddress, UInt32(raw.count))
      }
      defer { sf_bytes_free(res) }
      guard let p = res.ptr, res.len > 0 else { return nil }
      return try? JSONSerialization.jsonObject(with: Data(bytes: p, count: res.len)) as? [String: Any]
    }

    func state(view: [Double]) -> [String: Any]? {
      let res = sf_math_state(id, view[0], view[1], view[2], view[3])
      defer { sf_bytes_free(res) }
      guard let p = res.ptr, res.len > 0 else { return nil }
      return try? JSONSerialization.jsonObject(with: Data(bytes: p, count: res.len)) as? [String: Any]
    }
  }

  struct MathCardPayload {
    let graph: Data
    let png: Data
    let pdf: Data
    let size: CGSize

    func card(replacing old: SFGeoGebraCard?, size: CGSize) -> SFGeoGebraCard {
      let model = graph.base64EncodedString()
      let parsedMode = (try? JSONSerialization.jsonObject(with: graph) as? [String: Any])?["mode"] as? String
      let mode = parsedMode == "geometry" ? "geometry" : "graphing"
      var result =
        old ?? SFGeoGebraCard(worldRect: CGRect(origin: .zero, size: size), mode: mode, ggbBase64: model)
      result.mode = mode
      result.ggbBase64 = model
      result.ggbAssetHash = nil
      result.ggbByteCount = nil
      result.assetHash = nil
      result.assetByteCount = nil
      let now = Date().timeIntervalSince1970
      let minNext = old.map { $0.updatedAt.nextUp } ?? 0
      result.updatedAt = max(now, minNext)
      return result
    }

    // All FFI calls including destruction run on the same worker thread.
    static func make(_ data: Data, size: CGSize, center: CGPoint, zoom: Double) -> Self? {
      guard let rendered = renderOffscreen(
        data, size: size, center: center, zoom: zoom,
        theme: .pureWhite, includeDocuments: true, scaleOverride: nil),
        let png = rendered.png, let pdf = rendered.pdf
      else { return nil }
      return Self(graph: rendered.graph, png: png, pdf: pdf, size: size)
    }

    static func renderProjectionImage(
      _ data: Data, size: CGSize, center: CGPoint, zoom: Double, theme: MathPaperTheme
    ) -> UIImage? {
      renderOffscreen(
        data, size: size, center: center, zoom: zoom,
        theme: theme, includeDocuments: false, scaleOverride: 1.0)?.image
    }

    private static func renderOffscreen(
      _ data: Data, size: CGSize, center: CGPoint, zoom: Double,
      theme: MathPaperTheme, includeDocuments: Bool, scaleOverride: CGFloat?
    ) -> (graph: Data, image: UIImage?, png: Data?, pdf: Data?)? {
      let w = size.width
      let h = size.height
      guard w >= 1, h >= 1, w <= 4096, h <= 4096, zoom >= 1 else { return nil }
      let isolated = MathSession()
      let top = CGPoint(x: center.x - w / (2 * zoom), y: center.y + h / (2 * zoom))
      let bottom = CGPoint(x: center.x + w / (2 * zoom), y: center.y - h / (2 * zoom))
      guard isolated.apply(11, data: data), isolated.apply(28, top, bottom),
        let graph = isolated.snapshot()
      else { return nil }

      var fills = [SFMathFillVertex](repeating: SFMathFillVertex(), count: 16384)
      func sampleFills() -> Int {
        fills.withUnsafeMutableBufferPointer { p in
          Int(sf_math_fills(isolated.id, w, h, center.x, center.y, zoom, p.baseAddress, UInt32(p.count)))
        }
      }
      var fillCount = sampleFills()
      if fillCount < -1 && fillCount >= -500_000 {
        fills = [SFMathFillVertex](repeating: SFMathFillVertex(), count: -fillCount)
        fillCount = sampleFills()
      }
      if fillCount < 0 || fillCount > fills.count { fillCount = 0 }

      var strokes = [SFMathStroke](repeating: SFMathStroke(), count: 16384)
      func sampleStrokes() -> Int {
        strokes.withUnsafeMutableBufferPointer { p in
          Int(sf_math_frame(isolated.id, w, h, center.x, center.y, zoom, 0, 0, 0, p.baseAddress, UInt32(p.count)))
        }
      }
      var count = sampleStrokes()
      if count < -1 && count >= -250_000 {
        strokes = [SFMathStroke](repeating: SFMathStroke(), count: -count)
        count = sampleStrokes()
      }
      guard count >= 0, count <= strokes.count else { return nil }

      let labelBytes = sf_math_labels(isolated.id, w, h, center.x, center.y, zoom)
      let labels: [[String: Any]] = {
        defer { sf_bytes_free(labelBytes) }
        guard let p = labelBytes.ptr, labelBytes.len > 0 else { return [] }
        return (try? JSONSerialization.jsonObject(with: Data(bytes: p, count: labelBytes.len)) as? [[String: Any]]) ?? []
      }()

      let axes =
        (try? JSONSerialization.jsonObject(with: graph) as? [String: Any])?["axes"] as? Bool ?? true
      let rect = CGRect(origin: .zero, size: size)
      let tickColor: UIColor = theme == .pureWhite ? .darkGray : theme.tickColor
      let gridRGB = theme.gridRGB
      let axisRGB = theme.axisRGB
      func draw(_ c: CGContext) {
        c.setFillColor(theme.bgColor.cgColor)
        c.fill(rect)
        c.clip(to: rect)
        if fillCount >= 3 {
          var i = 0
          while i + 2 < fillCount {
            let v0 = fills[i], v1 = fills[i + 1], v2 = fills[i + 2]
            c.setFillColor(red: CGFloat(v0.color.x), green: CGFloat(v0.color.y), blue: CGFloat(v0.color.z), alpha: CGFloat(v0.color.w))
            c.move(to: CGPoint(x: CGFloat(v0.pos.x), y: CGFloat(v0.pos.y)))
            c.addLine(to: CGPoint(x: CGFloat(v1.pos.x), y: CGFloat(v1.pos.y)))
            c.addLine(to: CGPoint(x: CGFloat(v2.pos.x), y: CGFloat(v2.pos.y)))
            c.closePath()
            c.fillPath()
            i += 3
          }
        }
        c.setLineCap(.round)
        for s in strokes.prefix(count) {
          let a = s.endpoints
          var color = s.style
          let r = CGFloat(abs(color.w))
          if theme != .pureWhite {
            if abs(color.w - 0.4) < 0.001 {
              color.x = gridRGB.x
              color.y = gridRGB.y
              color.z = gridRGB.z
            } else if abs(color.w - 0.65) < 0.001 {
              color.x = axisRGB.x
              color.y = axisRGB.y
              color.z = axisRGB.z
            }
          }
          let p = CGPoint(x: CGFloat(a.x), y: CGFloat(a.y))
          let q = CGPoint(x: CGFloat(a.z), y: CGFloat(a.w))
          let rgb = CGColor(
            red: CGFloat(color.x), green: CGFloat(color.y), blue: CGFloat(color.z), alpha: color.w < 0 ? 0.18 : 1)
          if p == q {
            c.setFillColor(rgb)
            c.fillEllipse(in: CGRect(x: p.x - r, y: p.y - r, width: 2 * r, height: 2 * r))
          } else {
            c.setStrokeColor(rgb)
            c.setLineWidth(2 * r)
            c.move(to: p)
            c.addLine(to: q)
            c.strokePath()
          }
        }
        let step = sf_math_grid_step(zoom)
        let origin = CGPoint(x: w / 2 - center.x * zoom, y: h / 2 + center.y * zoom)
        let style = NSMutableParagraphStyle()
        style.alignment = .center
        func label(_ n: Double, _ x: Double, _ y: Double) {
          let box = CGRect(x: x, y: y, width: 48, height: 16)
          guard rect.contains(box) else { return }
          (String(format: "%.5g", n) as NSString).draw(
            in: box,
            withAttributes: [
              .font: UIFont.systemFont(ofSize: 11), .foregroundColor: tickColor,
              .paragraphStyle: style,
            ])
        }
        if step > 0 && axes {
          for i in stride(from: ceil(top.x / step), through: floor(bottom.x / step), by: 1)
          where i != 0 {
            label(i * step, origin.x + i * step * zoom - 24, origin.y + 4)
          }
          for i in stride(from: ceil(bottom.y / step), through: floor(top.y / step), by: 1)
          where i != 0 {
            label(i * step, origin.x - 50, origin.y - i * step * zoom - 8)
          }
        }
        for item in labels {
          guard let text = item["text"] as? String,
            let lx = item["x"] as? Double, let ly = item["y"] as? Double
          else { continue }
          let fontSize = item["size"] as? Double ?? 13
          let rawHex = item["color"] as? String ?? "#142136"
          let color = (theme.isDark && rawHex.lowercased() == "#142136")
            ? theme.labelColor
            : MathSVGIcon.colorFromHex(rawHex)
          (text as NSString).draw(
            at: CGPoint(x: lx, y: ly),
            withAttributes: [.font: UIFont.systemFont(ofSize: CGFloat(fontSize), weight: .medium), .foregroundColor: color])
        }
      }
      let format = UIGraphicsImageRendererFormat()
      format.opaque = true
      format.scale = scaleOverride ?? min(2, 4096 / max(w, h))
      let renderer = UIGraphicsImageRenderer(size: size, format: format)
      if includeDocuments {
        let png = renderer.pngData { draw($0.cgContext) }
        let pdf = UIGraphicsPDFRenderer(bounds: rect).pdfData { ctx in
          ctx.beginPage()
          draw(ctx.cgContext)
        }
        guard !png.isEmpty, !pdf.isEmpty else { return nil }
        return (graph, nil, png, pdf)
      }
      let image = renderer.image { draw($0.cgContext) }
      return (graph, image, nil, nil)
    }
  }

  enum MathPaperTheme: String, CaseIterable, Sendable {
    case pureWhite, warmIvory, darkSlate, blackboardGreen

    var isDark: Bool { self == .darkSlate || self == .blackboardGreen }

    var title: String {
      switch self {
      case .pureWhite: return "纯白"
      case .warmIvory: return "米白"
      case .darkSlate: return "深灰"
      case .blackboardGreen: return "黑板"
      }
    }

    var clearColor: MTLClearColor {
      switch self {
      case .pureWhite: return MTLClearColorMake(1, 1, 1, 1)
      case .warmIvory: return MTLClearColorMake(250.0 / 255, 248.0 / 255, 242.0 / 255, 1)
      case .darkSlate: return MTLClearColorMake(30.0 / 255, 33.0 / 255, 38.0 / 255, 1)
      case .blackboardGreen: return MTLClearColorMake(24.0 / 255, 53.0 / 255, 43.0 / 255, 1)
      }
    }

    var bgColor: UIColor {
      switch self {
      case .pureWhite: return .white
      case .warmIvory: return UIColor(red: 250.0 / 255, green: 248.0 / 255, blue: 242.0 / 255, alpha: 1)
      case .darkSlate: return UIColor(red: 30.0 / 255, green: 33.0 / 255, blue: 38.0 / 255, alpha: 1)
      case .blackboardGreen: return UIColor(red: 24.0 / 255, green: 53.0 / 255, blue: 43.0 / 255, alpha: 1)
      }
    }

    var gridRGB: SIMD3<Float> {
      switch self {
      case .pureWhite: return SIMD3(0.91, 0.935, 0.968)
      case .warmIvory: return SIMD3(0.86, 0.85, 0.82)
      case .darkSlate: return SIMD3(0.21, 0.23, 0.27)
      case .blackboardGreen: return SIMD3(0.17, 0.30, 0.25)
      }
    }

    var axisRGB: SIMD3<Float> {
      switch self {
      case .pureWhite: return SIMD3(0.55, 0.61, 0.69)
      case .warmIvory: return SIMD3(0.48, 0.50, 0.54)
      case .darkSlate: return SIMD3(0.46, 0.49, 0.54)
      case .blackboardGreen: return SIMD3(0.46, 0.62, 0.55)
      }
    }

    var tickColor: UIColor {
      switch self {
      case .pureWhite: return UIColor(red: 0.392, green: 0.455, blue: 0.545, alpha: 1)
      case .warmIvory: return UIColor(red: 0.341, green: 0.325, blue: 0.306, alpha: 1)
      case .darkSlate: return UIColor(red: 0.612, green: 0.639, blue: 0.686, alpha: 1)
      case .blackboardGreen: return UIColor(red: 0.655, green: 0.953, blue: 0.816, alpha: 1)
      }
    }

    var labelColor: UIColor {
      isDark
        ? UIColor(red: 0.953, green: 0.957, blue: 0.965, alpha: 1)
        : UIColor(red: 0.067, green: 0.094, blue: 0.153, alpha: 1)
    }
  }

  final class PlotSurface: MTKView, MTKViewDelegate {
    private var gpu: CAMetalLayer { layer as! CAMetalLayer }
    private var queue: MTLCommandQueue?
    private var strokePipeline: MTLRenderPipelineState?
    private var fillPipeline: MTLRenderPipelineState?
    nonisolated private static let baseBytes = 524_288
    // About twice the offscreen export limits, 144 MiB total across three slots.
    private static let fillLimit: Int32 = 1_048_576
    private static let strokeLimit: Int32 = 524_288
    private struct Demand {
      var samples = Array(repeating: 0, count: 120)
      var next = 0
      var full = false

      mutating func record(_ count: Int32) {
        samples[next] = Int(count) * 32
        next = (next + 1) % samples.count
        if next == 0 { full = true }
      }

      func target(_ capacity: Int, warning: Bool) -> Int {
        guard capacity > PlotSurface.baseBytes else { return capacity }
        if warning { return PlotSurface.baseBytes }
        guard full, let peak = samples.max(), peak < capacity / 4 else { return capacity }
        return max(PlotSurface.baseBytes, (peak + 16383) / 16384 * 16384)
      }
    }
    private var fillDemand = Demand()
    private var strokeDemand = Demand()
    private var trimSlots = Set<Int>()
    private var needsRetry = false

    private func freeSlot(_ i: Int) -> Bool {
      guard let cmd = pending[i] else { return true }
      return cmd.status == .completed || cmd.status == .error
    }

    private func trim(_ i: Int) {
      guard freeSlot(i), let device else { return }
      pending[i] = nil
      let warning = trimSlots.remove(i) != nil
      let fill = fillDemand.target(fillBuffers[i].length, warning: warning)
      let stroke = strokeDemand.target(strokeBuffers[i].length, warning: warning)
      if fill < fillBuffers[i].length,
        let smaller = device.makeBuffer(length: fill, options: .storageModeShared) {
        fillBuffers[i] = smaller
      }
      if stroke < strokeBuffers[i].length,
        let smaller = device.makeBuffer(length: stroke, options: .storageModeShared) {
        strokeBuffers[i] = smaller
      }
    }

    @objc private func memoryWarning(_ notification: Notification) {
      trimSlots = Set(fillBuffers.indices)
      for i in fillBuffers.indices { trim(i) }
    }

    private var strokeBuffers: [MTLBuffer] = []
    private var fillBuffers: [MTLBuffer] = []
    private var pending: [MTLCommandBuffer?] = [nil, nil, nil]
    let session = MathSession()
    var centerWorld = CGPoint.zero
    var zoom = 62.0
    let assist = PencilAssist()
    var preview: CGPoint?
    var dragging = false
    var onRenderSync: (() -> Void)?
    enum DragMode: UInt32 { case normal = 17, scale = 42, circleStep = 44 }
    private var dragTarget: (point: CGPoint, mode: DragMode)?

    var pipelines: BoardPipelines? {
      guard let queue, let strokePipeline, let fillPipeline else { return nil }
      return BoardPipelines(queue: queue, strokePipeline: strokePipeline, fillPipeline: fillPipeline)
    }

    func previewDrag(to point: CGPoint, mode: DragMode = .normal) {
      guard dragging else { return }
      dragTarget = (point, mode)
      refresh()
    }

    var radius = 16.0
    var failure: ((String) -> Void)?
    var paperTheme: MathPaperTheme = .pureWhite {
      didSet {
        if paperTheme != oldValue {
          lastBounds = .null
          backgroundColor = paperTheme.bgColor
          ticks.forEach { $0.foregroundColor = paperTheme.tickColor.cgColor }
          refresh()
        }
      }
    }
    var axesVisible = true {
      didSet {
        if axesVisible != oldValue {
          lastBounds = .null
          refresh()
        }
      }
    }

    func finishDrag(_ point: CGPoint?, mode: DragMode = .normal) -> Bool {
      guard dragging else { return false }
      dragging = false
      dragTarget = nil
      guard let point, session.apply(mode.rawValue, point, radius: radius / zoom) else {
        _ = session.apply(19)
        return false
      }
      return session.apply(18)
    }

    func world(_ p: CGPoint) -> CGPoint {
      CGPoint(
        x: centerWorld.x + (p.x - bounds.midX) / zoom,
        y: centerWorld.y - (p.y - bounds.midY) / zoom)
    }

    func viewBox() -> [Double] {
      let w = max(1, bounds.width)
      let h = max(1, bounds.height)
      return [
        centerWorld.x - w / (2 * zoom),
        centerWorld.y + h / (2 * zoom),
        centerWorld.x + w / (2 * zoom),
        centerWorld.y - h / (2 * zoom),
      ]
    }

    func configure() throws {
      guard sf_math_abi_version() == 1,
        MemoryLayout<SFMathStroke>.stride == 32,
        MemoryLayout<SFMathFillVertex>.stride == 32,
        let device = MTLCreateSystemDefaultDevice(),
        let library = device.makeDefaultLibrary(),
        let commands = device.makeCommandQueue()
      else { throw NSError(domain: "Metal", code: 1) }
      isPaused = true
      enableSetNeedsDisplay = true
      self.device = device
      colorPixelFormat = .bgra8Unorm
      delegate = self
      gpu.isOpaque = true
      assist.frame = bounds
      addSubview(assist)
      queue = commands

      let sd = MTLRenderPipelineDescriptor()
      sd.vertexFunction = library.makeFunction(name: "mathVertex")
      sd.fragmentFunction = library.makeFunction(name: "mathFragment")
      let sc = sd.colorAttachments[0]!
      sc.pixelFormat = gpu.pixelFormat
      sc.isBlendingEnabled = true
      sc.sourceRGBBlendFactor = .one
      sc.destinationRGBBlendFactor = .oneMinusSourceAlpha
      sc.sourceAlphaBlendFactor = .one
      sc.destinationAlphaBlendFactor = .oneMinusSourceAlpha
      strokePipeline = try device.makeRenderPipelineState(descriptor: sd)

      let fd = MTLRenderPipelineDescriptor()
      fd.vertexFunction = library.makeFunction(name: "mathFillVertex")
      fd.fragmentFunction = library.makeFunction(name: "mathFillFragment")
      let fc = fd.colorAttachments[0]!
      fc.pixelFormat = gpu.pixelFormat
      fc.isBlendingEnabled = true
      fc.sourceRGBBlendFactor = .one
      fc.destinationRGBBlendFactor = .oneMinusSourceAlpha
      fc.sourceAlphaBlendFactor = .one
      fc.destinationAlphaBlendFactor = .oneMinusSourceAlpha
      fillPipeline = try device.makeRenderPipelineState(descriptor: fd)

      for _ in 0..<3 {
        guard let sb = device.makeBuffer(length: Self.baseBytes, options: .storageModeShared),
          let fb = device.makeBuffer(length: Self.baseBytes, options: .storageModeShared)
        else { throw NSError(domain: "Metal", code: 2) }
        strokeBuffers.append(sb)
        fillBuffers.append(fb)
      }
      NotificationCenter.default.addObserver(self, selector: #selector(memoryWarning(_:)),
        name: UIApplication.didReceiveMemoryWarningNotification, object: nil)
    }

    enum Motion { case track, fold, reveal }
    private var motions = Set<Motion>()
    func animate(_ motion: Motion, active: Bool) {
      if active { motions.insert(motion) } else { motions.remove(motion) }
      let idle = motions.isEmpty
      guard idle != isPaused else { return }
      preferredFramesPerSecond = window?.screen.maximumFramesPerSecond ?? 60
      enableSetNeedsDisplay = idle
      isPaused = idle
      refresh()
    }

    func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {
      lastBounds = .null
      refresh()
    }

    func refresh() {
      if isPaused { setNeedsDisplay() }
    }

    private var ticks: [CATextLayer] = []
    private var labelLayers: [CATextLayer] = []
    private var lastBounds = CGRect.null
    private var lastCenter = CGPoint.zero
    private var lastZoom = 0.0

    private func updateTicks() {
      if !axesVisible {
        ticks.forEach { $0.isHidden = true }
        return
      }
      guard lastBounds != bounds || lastCenter != centerWorld || lastZoom != zoom else { return }
      lastBounds = bounds
      lastCenter = centerWorld
      lastZoom = zoom
      let step = sf_math_grid_step(zoom)
      guard step > 0 else { return }
      let origin = CGPoint(
        x: bounds.midX - centerWorld.x * zoom, y: bounds.midY + centerWorld.y * zoom)
      var used = 0
      CATransaction.begin()
      CATransaction.setDisableActions(true)
      defer { CATransaction.commit() }
      func place(_ value: Double, _ x: Double, _ y: Double) {
        guard x >= 0, y >= 0, x + 48 <= bounds.width, y + 16 <= bounds.height else { return }
        if used == ticks.count {
          let label = CATextLayer()
          label.contentsScale = gpu.contentsScale
          label.foregroundColor = paperTheme.tickColor.cgColor
          label.fontSize = 11
          label.alignmentMode = .center
          gpu.addSublayer(label)
          ticks.append(label)
        }
        let label = ticks[used]
        label.foregroundColor = paperTheme.tickColor.cgColor
        label.frame = CGRect(x: x, y: y, width: 48, height: 16)
        label.string = String(format: "%.5g", value)
        label.isHidden = false
        used += 1
      }
      let low = world(CGPoint(x: 0, y: bounds.height))
      let high = world(CGPoint(x: bounds.width, y: 0))
      for i in stride(from: ceil(low.x / step), through: floor(high.x / step), by: 1) where i != 0 {
        place(i * step, origin.x + i * step * zoom - 24, origin.y + 4)
      }
      for i in stride(from: ceil(low.y / step), through: floor(high.y / step), by: 1) where i != 0 {
        place(i * step, origin.x - 50, origin.y - i * step * zoom - 8)
      }
      for i in used..<ticks.count { ticks[i].isHidden = true }
    }

    private let labels = BoardLabels()
    private func updateObjectLabels() {
      labels.read(session, size: bounds.size, center: centerWorld, zoom: zoom)
      CATransaction.begin()
      CATransaction.setDisableActions(true)
      defer { CATransaction.commit() }
      var used = 0
      for item in labels.items {
        let (text, lx, ly, fontSize) = (item.text, item.x, item.y, item.size)
        let color = paperTheme.isDark && item.rgb == 0x142136 ? paperTheme.labelColor : item.color
        if used == labelLayers.count {
          let layer = CATextLayer()
          layer.contentsScale = gpu.contentsScale
          layer.alignmentMode = .left
          layer.shadowOpacity = 1
          layer.shadowRadius = 3
          layer.shadowOffset = .zero
          gpu.addSublayer(layer)
          labelLayers.append(layer)
        }
        let layer = labelLayers[used]
        let font = UIFont.systemFont(ofSize: fontSize, weight: .medium)
        let size = (text as NSString).size(withAttributes: [.font: font])
        layer.font = font
        layer.fontSize = fontSize
        layer.foregroundColor = color.cgColor
        layer.shadowColor = paperTheme.bgColor.cgColor
        layer.string = text
        layer.frame = CGRect(x: lx, y: ly, width: ceil(size.width) + 6, height: ceil(size.height) + 4)
        layer.isHidden = false
        used += 1
      }
      for i in used..<labelLayers.count { labelLayers[i].isHidden = true }
    }

    func draw(in view: MTKView) {
      guard window != nil, bounds.width > 1, bounds.height > 1,
        let strokePipeline, let fillPipeline, let queue,
        strokeBuffers.count == 3, fillBuffers.count == 3
      else { return }
      guard let i = pending.indices.first(where: freeSlot) else {
        needsRetry = true
        return
      }
      trim(i)
      if dragging, let target = dragTarget {
        _ = session.apply(target.mode.rawValue, target.point, radius: radius / zoom)
        dragTarget = nil
      }
      let p = preview ?? .zero
      func sampleFills() -> Int32 {
        sf_math_fills(
          session.id, bounds.width, bounds.height, centerWorld.x, centerWorld.y, zoom,
          fillBuffers[i].contents(), UInt32(fillBuffers[i].length / 32))
      }
      var fillCount = sampleFills()
      if fillCount < -1, fillCount >= -Self.fillLimit,
        let bigger = gpu.device?.makeBuffer(
          length: ((Int(-fillCount) * 32 + 16383) / 16384) * 16384, options: .storageModeShared)
      {
        fillBuffers[i] = bigger
        fillCount = sampleFills()
      }
      func sampleStrokes() -> Int32 {
        sf_math_frame(
          session.id, bounds.width, bounds.height, centerWorld.x, centerWorld.y, zoom,
          p.x, p.y, preview == nil ? 0 : radius / zoom,
          strokeBuffers[i].contents(), UInt32(strokeBuffers[i].length / 32))
      }
      var count = sampleStrokes()
      if count < -1, count >= -Self.strokeLimit,
        let bigger = gpu.device?.makeBuffer(
          length: ((Int(-count) * 32 + 16383) / 16384) * 16384, options: .storageModeShared)
      {
        strokeBuffers[i] = bigger
        count = sampleStrokes()
      }
      if fillCount < -1 {
        fillCount = 0
        failure?("填充过于复杂，已仅显示线条")
      }
      if count < -1 {
        failure?("线条过于复杂，已保留上一帧")
        return
      }
      guard count >= 0, fillCount >= 0, let frame = currentDrawable, let cmd = queue.makeCommandBuffer() else {
        failure?("画面生成失败")
        return
      }
      let pipelines = BoardPipelines(queue: queue, strokePipeline: strokePipeline, fillPipeline: fillPipeline)
      guard pipelines.encode(cmd, frame.texture, bounds, paperTheme, fillBuffers[i], fillCount,
                             strokeBuffers[i], count) else { return }
      assist.magnify(cmd, pipelines, paperTheme, fillBuffers[i], fillCount, strokeBuffers[i], count)
      fillDemand.record(fillCount)
      strokeDemand.record(count)
      pending[i] = cmd
      // Idle slots may never be selected again after a complex scene disappears.
      for slot in pending.indices where slot != i { trim(slot) }
      cmd.addCompletedHandler { [weak self] _ in
        DispatchQueue.main.async {
          guard let self else { return }
          self.trim(i)
          if self.needsRetry {
            self.needsRetry = false
            self.refresh()
          }
        }
      }
      cmd.present(frame)
      cmd.commit()
      updateTicks()
      updateObjectLabels()
      onRenderSync?()
    }
  }

  /// Synchronized Metal view for the derivative dual viewport (m11).
  final class DerivPlotSurface: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    private var gpu: CAMetalLayer { layer as! CAMetalLayer }
    private var queue: MTLCommandQueue?
    private var strokePipeline: MTLRenderPipelineState?
    private var strokeBuffers: [MTLBuffer] = []
    private var pending: [MTLCommandBuffer?] = [nil, nil, nil]
    private var frameIndex = 0
    private var lastBounds = CGRect.null
    private var cursorX: Double?

    weak var session: MathSession?
    var curveIndex: UInt32 = 0
    var centerX: Double = 0
    var centerY: Double = 0
    var zoom: Double = 48
    var paperTheme: MathPaperTheme = .pureWhite
    var onCursorChanged: ((Double?) -> Void)?

    override init(frame: CGRect) {
      super.init(frame: frame)
      isOpaque = true
      backgroundColor = paperTheme.bgColor
      gpu.contentsScale = window?.screen.scale ?? 2
      isMultipleTouchEnabled = false
      let pan = UIPanGestureRecognizer(target: self, action: #selector(handleScrub(_:)))
      addGestureRecognizer(pan)
      let tap = UITapGestureRecognizer(target: self, action: #selector(handleTap(_:)))
      addGestureRecognizer(tap)
      setupMetal()
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    private func setupMetal() {
      guard let device = MTLCreateSystemDefaultDevice(),
        let library = device.makeDefaultLibrary(),
        let commands = device.makeCommandQueue()
      else { return }
      gpu.device = device
      gpu.pixelFormat = .bgra8Unorm
      gpu.isOpaque = true
      queue = commands
      let sd = MTLRenderPipelineDescriptor()
      sd.vertexFunction = library.makeFunction(name: "mathVertex")
      sd.fragmentFunction = library.makeFunction(name: "mathFragment")
      let sc = sd.colorAttachments[0]!
      sc.pixelFormat = gpu.pixelFormat
      sc.isBlendingEnabled = true
      sc.sourceRGBBlendFactor = .one
      sc.destinationRGBBlendFactor = .oneMinusSourceAlpha
      sc.sourceAlphaBlendFactor = .one
      sc.destinationAlphaBlendFactor = .oneMinusSourceAlpha
      strokePipeline = try? device.makeRenderPipelineState(descriptor: sd)
      for _ in 0..<3 {
        if let sb = device.makeBuffer(length: 262_144, options: .storageModeShared) {
          strokeBuffers.append(sb)
        }
      }
    }

    @objc private func handleTap(_ g: UITapGestureRecognizer) {
      let sx = g.location(in: self).x
      let wx = centerX + (Double(sx) - Double(bounds.width) * 0.5) / max(zoom, 1)
      cursorX = wx
      onCursorChanged?(wx)
      render()
    }

    @objc private func handleScrub(_ g: UIPanGestureRecognizer) {
      switch g.state {
      case .began, .changed:
        let sx = g.location(in: self).x
        let wx = centerX + (Double(sx) - Double(bounds.width) * 0.5) / max(zoom, 1)
        cursorX = wx
        onCursorChanged?(wx)
        render()
      default:
        break
      }
    }

    func setCursorX(_ x: Double?) {
      cursorX = x
      render()
    }

    override func layoutSubviews() {
      super.layoutSubviews()
      guard bounds.size != lastBounds.size, bounds.width > 0, bounds.height > 0 else { return }
      lastBounds = bounds
      let scale = window?.screen.scale ?? 2
      gpu.contentsScale = scale
      gpu.drawableSize = CGSize(width: bounds.width * scale, height: bounds.height * scale)
      render()
    }

    func render() {
      guard !isHidden, bounds.width >= 2, bounds.height >= 2,
        let session, let queue, let strokePipeline, strokeBuffers.count == 3
      else { return }
      let i = frameIndex % 3
      if let old = pending[i], old.status != .completed, old.status != .error {
        old.waitUntilCompleted()
      }
      frameIndex += 1
      let cap = UInt32(strokeBuffers[i].length / MemoryLayout<SFMathStroke>.stride)
      let rawPtr = strokeBuffers[i].contents()
      let count = sf_math_deriv_frame(
        session.id, curveIndex,
        Double(bounds.width), Double(bounds.height),
        centerX, centerY, zoom,
        cursorX ?? .nan,
        rawPtr, cap)
      guard count >= 0, let frame = gpu.nextDrawable(), let cmd = queue.makeCommandBuffer() else {
        return
      }
      let pass = MTLRenderPassDescriptor()
      pass.colorAttachments[0].texture = frame.texture
      pass.colorAttachments[0].loadAction = .clear
      pass.colorAttachments[0].clearColor = paperTheme.clearColor
      pass.colorAttachments[0].storeAction = .store
      guard let e = cmd.makeRenderCommandEncoder(descriptor: pass) else { return }
      var size = SIMD2<Float>(Float(bounds.width), Float(bounds.height))
      if count > 0 {
        e.setRenderPipelineState(strokePipeline)
        e.setVertexBuffer(strokeBuffers[i], offset: 0, index: 0)
        e.setVertexBytes(&size, length: 8, index: 1)
        e.drawPrimitives(
          type: .triangleStrip, vertexStart: 0, vertexCount: 4, instanceCount: Int(count))
      }
      e.endEncoding()
      pending[i] = cmd
      cmd.present(frame)
      cmd.commit()
    }
  }

struct BoardPipelines {
  let queue: MTLCommandQueue
  let strokePipeline, fillPipeline: MTLRenderPipelineState
  func encode(_ cmd: MTLCommandBuffer, _ texture: MTLTexture, _ bounds: CGRect,
              _ paperTheme: MathPaperTheme, _ fills: MTLBuffer, _ fillCount: Int32,
              _ strokes: MTLBuffer, _ count: Int32, viewport: MTLViewport? = nil) -> Bool {
      if viewport == nil && paperTheme != .pureWhite && count > 0 {
        let grid = paperTheme.gridRGB
        let axis = paperTheme.axisRGB
        let ptr = strokes.contents().assumingMemoryBound(to: SFMathStroke.self)
        for idx in 0..<Int(count) {
          let w = ptr[idx].style.w
          if paperTheme.isDark && abs(w - 0.55) < 0.001 && ptr[idx].style.x == 0.726 {
            ptr[idx].style.x = 0.32
            ptr[idx].style.y = 0.37
            ptr[idx].style.z = 0.44
          } else if abs(w - 0.4) < 0.001 {
            ptr[idx].style.x = grid.x
            ptr[idx].style.y = grid.y
            ptr[idx].style.z = grid.z
          } else if abs(w - 0.65) < 0.001 {
            ptr[idx].style.x = axis.x
            ptr[idx].style.y = axis.y
            ptr[idx].style.z = axis.z
          }
        }
      }
      let pass = MTLRenderPassDescriptor()
      pass.colorAttachments[0].texture = texture
      pass.colorAttachments[0].loadAction = .clear
      pass.colorAttachments[0].clearColor = paperTheme.clearColor
      pass.colorAttachments[0].storeAction = .store
      guard let e = cmd.makeRenderCommandEncoder(descriptor: pass) else { return false }
      if let viewport { e.setViewport(viewport) }
      var size = SIMD2<Float>(Float(bounds.width), Float(bounds.height))
      if fillCount >= 3 {
        e.setRenderPipelineState(fillPipeline)
        e.setVertexBuffer(fills, offset: 0, index: 0)
        e.setVertexBytes(&size, length: 8, index: 1)
        e.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: Int(fillCount))
      }
      if count > 0 {
        e.setRenderPipelineState(strokePipeline)
        e.setVertexBuffer(strokes, offset: 0, index: 0)
        e.setVertexBytes(&size, length: 8, index: 1)
        e.drawPrimitives(
          type: .triangleStrip, vertexStart: 0, vertexCount: 4, instanceCount: Int(count))
      }
      e.endEncoding()
      return true
  }
}
