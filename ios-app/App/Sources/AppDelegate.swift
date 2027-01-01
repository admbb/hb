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
    window.makeKeyAndVisible()

    #if DEBUG
    let env = ProcessInfo.processInfo.environment
    if let fixture = env["MATH_FIXTURE"],
      let url = Bundle.main.url(forResource: fixture, withExtension: "sfgraph"),
      let data = try? Data(contentsOf: url)
    {
      _ = board.openCardModel(data.base64EncodedString())
    }
    if env["MATH_EXACT"] == "1" || env["MATH_DUAL_VIEW"] == "1" || env["MATH_DERIV_ORDER"] == "2" {
      board.applyDebugM11(
        exact: env["MATH_EXACT"] == "1",
        dualView: env["MATH_DUAL_VIEW"] == "1",
        derivOrder: env["MATH_DERIV_ORDER"] == "2" ? 2 : 1)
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
    if env["MATH_LAYERS_TAB"] == "1" {
      board.showDebugLayersTab()
    }
    if env["MATH_HIDE_STATUS_BAR"] == "1" {
      SMDisplayPreferences.setStatusBarHidden(true)
    } else if env["MATH_HIDE_STATUS_BAR"] == "0" {
      SMDisplayPreferences.setStatusBarHidden(false)
    }
    let skipSplash = env["MATH_SKIP_SPLASH"] == "1"
    if !skipSplash && SMLaunchAnimationPreferences.isEnabled() {
      let splash = SMLaunchSplashView.present(in: window, isPreview: env["MATH_SPLASH_PREVIEW"] == "1")
      if let freezeMs = env["MATH_SPLASH_FREEZE_MS"].flatMap(Double.init) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) {
          splash.freeze(at: freezeMs)
        }
      }
    }
    if env["MATH_SETTINGS"] == "1" {
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) {
        board.presentAppSettings()
      }
    }
    if env["MATH_OPEN_3D"] == "1" {
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) {
        board.present3DLab()
      }
    }
    if env["MATH_CLASSROOM_CHECK"] == "1" {
      DispatchQueue.main.asyncAfter(deadline:.now()+0.5) { board.checkClassroom() }
    }
    if env["MATH_OPEN_DYN"] == "1" {
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) {
        board.presentDynLab()
      }
    }
    if env["MATH_SSOT_DEMO"] == "1" {
      let beat = env["MATH_SSOT_BEAT"].flatMap(Int.init) ?? 0
      board.loadDebugSSOTDemo(beat: beat)
    }
    if let dMode = env["MATH_DIRECTOR_MODE"], !dMode.isEmpty {
      board.setDebugDirectorMode(dMode)
    }
    if let wsMode = env["MATH_WORKSPACE_MODE"], wsMode == "geometry" || wsMode == "3d" || wsMode == "dyn" || wsMode == "2d" {
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) {
        board.setWorkspaceMode(wsMode)
      }
    }
    #else
    if SMLaunchAnimationPreferences.isEnabled() {
      _ = SMLaunchSplashView.present(in: window)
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
    guard let board else { return }
    let current = board.beginExternalImport()
    DispatchQueue.global(qos: .userInitiated).async { [weak board] in
      guard let data = GraphInput.read(url) else { return }
      DispatchQueue.main.async { [weak board] in
        guard current() else { return }
        board?.replaceDocumentFromExternal(data)
      }
    }
  }
}
