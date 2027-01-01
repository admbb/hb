import AVFoundation
import CSampiMathCore
import Metal
import UIKit

/// Owns an isolated, thread-local Rust session for the duration of a synchronous export.
struct BoardMovie {
  enum Range {
    case orbit(Int)
    case fold(Int)
    case director(Int)
    var frames: Int {
      switch self {
      case .orbit: return 360
      case .fold: return 181
      case .director(let count): return count * 180
      }
    }
  }
  let graph: Data
  let size: CGSize
  let center: CGPoint
  let zoom: Double
  let theme: MathPaperTheme
  let pipelines: BoardPipelines
  let range: Range

  func write() throws -> URL {
    let session = MathSession()
    let failure = CocoaError(.fileWriteUnknown)
    guard size.width > 1, size.height > 1, session.apply(11, data: graph) else { throw failure }
    let scale = 1920 / max(size.width, size.height)
    let width = max(2, Int(size.width * scale / 2) * 2)
    let height = max(2, Int(size.height * scale / 2) * 2)
    let url = FileManager.default.temporaryDirectory.appendingPathComponent(
      UUID().uuidString + ".mp4")
    let writer = try AVAssetWriter(outputURL: url, fileType: .mp4)
    var success = false
    defer {
      if !success {
        if writer.status == .writing { writer.cancelWriting() }
        try? FileManager.default.removeItem(at: url)
      }
    }
    let input = AVAssetWriterInput(
      mediaType: .video,
      outputSettings: [
        AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: width, AVVideoHeightKey: height,
        AVVideoCompressionPropertiesKey: [
          AVVideoAverageBitRateKey: 12_000_000, AVVideoExpectedSourceFrameRateKey: 60,
        ],
      ])
    let adapter = AVAssetWriterInputPixelBufferAdaptor(
      assetWriterInput: input,
      sourcePixelBufferAttributes: [
        kCVPixelBufferWidthKey as String: width, kCVPixelBufferHeightKey as String: height,
        kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
        kCVPixelBufferMetalCompatibilityKey as String: true,
        kCVPixelBufferIOSurfacePropertiesKey as String: [:] as [String: Any],
      ])
    guard writer.canAdd(input) else { throw failure }
    writer.add(input)
    guard writer.startWriting() else { throw writer.error ?? failure }
    writer.startSession(atSourceTime: .zero)
    let device = pipelines.queue.device
    var cache: CVMetalTextureCache?
    guard CVMetalTextureCacheCreate(nil, nil, device, nil, &cache) == kCVReturnSuccess,
      let cache, let pool = adapter.pixelBufferPool
    else { throw failure }
    var fills = device.makeBuffer(length: 524288, options: .storageModeShared)
    var strokes = device.makeBuffer(length: 524288, options: .storageModeShared)
    func sample(_ buffer: inout MTLBuffer?, _ draw: (UnsafeMutableRawPointer, UInt32) -> Int32)
      throws -> Int32
    {
      for _ in 0..<2 {
        guard let b = buffer else { throw failure }
        let count = draw(b.contents(), UInt32(b.length / 32))
        if count >= 0 { return count }
        guard count < -1, count >= -4_000_000 else { throw failure }
        buffer = device.makeBuffer(length: Int(-count) * 32, options: .storageModeShared)
      }
      throw failure
    }
    let labels = BoardLabels()
    var formulas = [BoardFields]()
    var binding = MetricBinding([])
    var values = [Double]()
    if case .director = range {
      guard
        session.exec(["action": "director_set_mode", "mode": "present"])?["ok"] as? Bool == true
      else { throw failure }
    }
    if case .orbit(let index) = range {
      guard session.apply(32, slot: Int32(index)) else { throw failure }
    }
    for frame in 0..<range.frames {
      let deadline = Date().addingTimeInterval(30)
      while !input.isReadyForMoreMediaData {
        guard writer.status == .writing, Date() < deadline else { throw writer.error ?? failure }
        Thread.sleep(forTimeInterval: 0.002)
      }
      try autoreleasepool {
        let beat = frame / 180
        var reload = frame == 0
        switch range {
        case .orbit:
          guard sf_math_tick(session.id, session.revision, Double(frame) / 60).isFinite else {
            throw failure
          }
        case .fold(let index):
          guard session.apply(36, CGPoint(x: frame, y: 0), slot: Int32(index)) else {
            throw failure
          }
        case .director:
          reload = frame % 180 == 0
          if reload {
            guard
              session.exec(["action": "director_set", "enabled": true, "beat": beat])?["ok"]
                as? Bool == true
            else { throw failure }
          }
          if frame % 180 <= 30 {
            _ = session.apply(38, CGPoint(x: Double(frame % 180) / 30, y: 0))
          }
        }
        if reload, let state = session.state(view: [-5, 5, 5, -5]) {
          let beats = (state["director"] as? BoardFields)?["beats"] as? [BoardFields] ?? []
          var visible: [String]?
          if case .director = range, beats.indices.contains(beat) {
            visible = beats[beat]["pinnedFormulaIds"] as? [String]
          }
          formulas = (state["pinnedFormulas"] as? [BoardFields] ?? []).filter {
            $0["sketch"] as? Bool != true && visible?.contains($0["id"] as? String ?? "") != false
          }
          binding = MetricBinding(state["nodes"] as? [BoardFields] ?? [])
          var params = GeometryDocument().params
          for row in state["sliders"] as? [[Any]] ?? [] {
            if row.count > 1, let key = row[0] as? String, let value = row[1] as? Double {
              params[key] = value
            }
          }
          for card in formulas {
            if let pv = card["paramVals"] as? [String: Double] { params.merge(pv) { _, v in v } }
          }
          values = binding.bind(
            session, expressions: formulas.map { $0["expr"] as? String ?? "" },
            params: params, snap: false)
        }
        let nf = try sample(&fills) {
          sf_math_fills(session.id, size.width, size.height, center.x, center.y, zoom, $0, $1)
        }
        let ns = try sample(&strokes) {
          sf_math_frame(
            session.id, size.width, size.height, center.x, center.y, zoom, 0, 0, 0, $0, $1)
        }
        // Omit interaction halos while preserving the shared render buffers.
        var visibleCount = 0
        if let strokes {
          let lines = strokes.contents().assumingMemoryBound(to: SFMathStroke.self)
          for j in 0..<Int(ns) where lines[j].style.w >= 0 {
            if visibleCount != j { lines[visibleCount] = lines[j] }
            visibleCount += 1
          }
        }
        var pixel: CVPixelBuffer?
        var target: CVMetalTexture?
        guard let fills, let strokes,
          CVPixelBufferPoolCreatePixelBuffer(nil, pool, &pixel) == kCVReturnSuccess, let pixel,
          CVMetalTextureCacheCreateTextureFromImage(
            nil, cache, pixel, nil, .bgra8Unorm, width, height, 0, &target) == kCVReturnSuccess,
          let target, let texture = CVMetalTextureGetTexture(target),
          let cmd = pipelines.queue.makeCommandBuffer(),
          pipelines.encode(
            cmd, texture, CGRect(origin: .zero, size: size), theme, fills, nf, strokes,
            Int32(visibleCount))
        else { throw failure }
        cmd.commit()
        labels.read(session, size: size, center: center, zoom: zoom)
        withExtendedLifetime(target) { cmd.waitUntilCompleted() }
        guard cmd.status == .completed else { throw failure }
        if !labels.items.isEmpty || !formulas.isEmpty {
          guard CVPixelBufferLockBaseAddress(pixel, []) == kCVReturnSuccess else { throw failure }
          defer { CVPixelBufferUnlockBaseAddress(pixel, []) }
          guard
            let ctx = CGContext(
              data: CVPixelBufferGetBaseAddress(pixel), width: width, height: height,
              bitsPerComponent: 8, bytesPerRow: CVPixelBufferGetBytesPerRow(pixel),
              space: CGColorSpaceCreateDeviceRGB(),
              bitmapInfo: CGBitmapInfo.byteOrder32Little.rawValue
                | CGImageAlphaInfo.premultipliedFirst.rawValue)
          else { throw failure }
          ctx.translateBy(x: 0, y: CGFloat(height))
          ctx.scaleBy(x: CGFloat(width) / size.width, y: -CGFloat(height) / size.height)
          UIGraphicsPushContext(ctx)
          defer { UIGraphicsPopContext() }
          for label in labels.items {
            (label.text as NSString).draw(
              at: CGPoint(x: label.x, y: label.y),
              withAttributes: [
                .font: UIFont.systemFont(ofSize: label.size, weight: .medium),
                .foregroundColor: theme.isDark ? theme.labelColor : label.color,
              ])
          }
          let current = binding.read(session, into: &values)
          for (i, card) in formulas.enumerated() {
            guard let expr = card["expr"] as? String else { continue }
            let value = current ? values[2 + binding.ids.count + i] : .nan
            let formula =
              expr.replacingOccurrences(of: "*", with: " · ")
              + (value.isFinite ? String(format: " = %.5g", value) : "")
            (formula as NSString).draw(
              at: CGPoint(x: card["x"] as? Double ?? 20, y: card["y"] as? Double ?? 90),
              withAttributes: [
                .font: UIFont.systemFont(ofSize: 20, weight: .semibold),
                .foregroundColor: theme.labelColor,
              ])
          }
        }
        guard
          adapter.append(pixel, withPresentationTime: CMTime(value: Int64(frame), timescale: 60))
        else { throw writer.error ?? failure }
      }
    }
    input.markAsFinished()
    writer.endSession(atSourceTime: CMTime(value: Int64(range.frames), timescale: 60))
    let done = DispatchSemaphore(value: 0)
    writer.finishWriting { done.signal() }
    guard done.wait(timeout: .now() + 60) == .success, writer.status == .completed else {
      throw writer.error ?? failure
    }
    success = true
    return url
  }
}
