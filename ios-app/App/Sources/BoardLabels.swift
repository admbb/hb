import CSampiMathCore
import UIKit

struct BoardLabel {
  let text: String
  let x, y, size: Double
  let rgb: UInt32
  var color: UIColor {
    UIColor(
      red: CGFloat(rgb >> 16) / 255, green: CGFloat((rgb >> 8) & 255) / 255,
      blue: CGFloat(rgb & 255) / 255, alpha: 1)
  }
}

final class BoardLabels {
  private(set) var items = [BoardLabel]()
  func read(_ session: MathSession, size: CGSize, center: CGPoint, zoom: Double) {
    items.removeAll(keepingCapacity: true)
    withExtendedLifetime(self) {
      sf_math_visit_labels(
        session.id, size.width, size.height, center.x, center.y, zoom,
        Unmanaged.passUnretained(self).toOpaque()
      ) { context, bytes, count, x, y, size, rgb in
        guard let context, let bytes else { return }
        let text = String(decoding: UnsafeBufferPointer(start: bytes, count: count), as: UTF8.self)
        Unmanaged<BoardLabels>.fromOpaque(context).takeUnretainedValue().items.append(
          BoardLabel(text: text, x: x, y: y, size: size, rgb: rgb))
      }
    }
  }
}
