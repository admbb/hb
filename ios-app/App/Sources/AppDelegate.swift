import UIKit

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
  func application(
    _ application: UIApplication,
    configurationForConnecting connectingSceneSession: UISceneSession,
    options: UIScene.ConnectionOptions
  ) -> UISceneConfiguration {
    let config = UISceneConfiguration(name: "Default", sessionRole: connectingSceneSession.role)
    config.delegateClass = SceneDelegate.self
    return config
  }
}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
  var window: UIWindow?
  private var board: NativeMathBoard?

  func scene(
    _ scene: UIScene,
    willConnectTo session: UISceneSession,
    options connectionOptions: UIScene.ConnectionOptions
  ) {
    guard let windowScene = scene as? UIWindowScene else { return }
    let window = UIWindow(windowScene: windowScene)
    let board = NativeMathBoard()
    self.board = board
    window.rootViewController = board
    self.window = window
    if SMLaunchAnimationPreferences.isEnabled() {
      _ = SMLaunchSplashView.present(in: window)
    }
    window.makeKeyAndVisible()

    #if DEBUG
    if let fixture = ProcessInfo.processInfo.environment["MATH_FIXTURE"],
      let url = Bundle.main.url(forResource: fixture, withExtension: "sfgraph"),
      let data = try? Data(contentsOf: url)
    {
      _ = board.openCardModel(data.base64EncodedString())
    }
    let env = ProcessInfo.processInfo.environment
    if env["MATH_EXACT"] == "1" || env["MATH_DUAL_VIEW"] == "1" {
      board.applyDebugM11(exact: env["MATH_EXACT"] == "1", dualView: env["MATH_DUAL_VIEW"] == "1")
    }
    if env["MATH_DIRECTOR"] == "1" {
      board.startDebugDirector()
    }
    if env["MATH_CORNERS_COLLAPSED"] == "1" {
      board.setDebugCornersCollapsed(true)
    }
    if env["MATH_TOOLS_TAB"] == "1" {
      board.showDebugToolsTab()
    }
    #endif

    if let url = connectionOptions.urlContexts.first?.url {
      openDocument(at: url)
    }
  }

  func scene(_ scene: UIScene, openURLContexts URLContexts: Set<UIOpenURLContext>) {
    guard let url = URLContexts.first?.url else { return }
    openDocument(at: url)
  }

  private func openDocument(at url: URL) {
    let accessed = url.startAccessingSecurityScopedResource()
    defer { if accessed { url.stopAccessingSecurityScopedResource() } }
    guard let data = try? Data(contentsOf: url), data.count <= 2_097_152 else { return }
    _ = board?.openCardModel(data.base64EncodedString())
  }
}
