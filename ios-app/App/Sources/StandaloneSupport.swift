import UIKit

enum SFDesignTokens {
  @MainActor static func button(type: UIButton.ButtonType = .system) -> UIButton {
    let button = UIButton(type: type)
    applyNoPlatterHover(to: button)
    return button
  }

  @MainActor static func button(
    configuration: UIButton.Configuration, primaryAction: UIAction? = nil
  ) -> UIButton {
    let button = UIButton(configuration: configuration, primaryAction: primaryAction)
    applyNoPlatterHover(to: button)
    return button
  }

  @MainActor static func applyNoPlatterHover(to button: UIButton) {
    button.isPointerInteractionEnabled = true
    if #available(iOS 17.0, *) { button.hoverStyle = nil }
  }
}

struct SFGeoGebraCard: Identifiable, Codable, Equatable {
  let id: String
  var worldRect: CGRect
  var mode: String
  var ggbBase64: String
  var ggbAssetHash: String?
  var ggbByteCount: Int?
  var assetHash: String?
  var assetByteCount: Int?
  var updatedAt: TimeInterval

  init(
    id: String = UUID().uuidString,
    worldRect: CGRect,
    mode: String = "graphing",
    ggbBase64: String,
    updatedAt: TimeInterval = Date().timeIntervalSince1970
  ) {
    self.id = id
    self.worldRect = worldRect
    self.mode = mode
    self.ggbBase64 = ggbBase64
    self.updatedAt = updatedAt
  }
}
