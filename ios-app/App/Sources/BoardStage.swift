import UIKit

final class BoardLayer: UIView {
  override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
    let hit = super.hitTest(point, with: event)
    return hit === self ? nil : hit
  }
}

@MainActor final class BoardStage {
  let canvas = BoardLayer(), laser = BoardLayer(), content = BoardLayer()
  let micro = BoardLayer(), chrome = BoardLayer(), drawer = BoardLayer(), modal = BoardLayer()

  func install(in view: UIView) {
    for (z, layer) in zip(
      [10, 20, 30, 40, 50, 60, 80], [canvas, laser, content, micro, chrome, drawer, modal])
    {
      layer.accessibilityIdentifier = "stage.z\(z)"
      layer.backgroundColor = .clear
      layer.isOpaque = false
      layer.frame = view.bounds
      layer.autoresizingMask = [.flexibleWidth, .flexibleHeight]
      view.addSubview(layer)
    }
    laser.isUserInteractionEnabled = false
  }
}
