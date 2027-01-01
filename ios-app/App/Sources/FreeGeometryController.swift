import UIKit
import WebKit

/// Keep this workspace alive across dismissals. Its two examples have their own
/// geometry and parameter names, independent of the current .sfgraph document.
final class FreeGeometryController: UIViewController, WKNavigationDelegate {
  private let canvas = WKWebView()

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .white
    overrideUserInterfaceStyle = .light
    canvas.navigationDelegate = self
    canvas.scrollView.contentInsetAdjustmentBehavior = .never
    canvas.scrollView.bounces = false
    canvas.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(canvas)
    let back = UIButton(type: .system)
    back.setImage(UIImage(systemName: "chevron.backward"), for: .normal)
    back.accessibilityLabel = "返回工作台"
    back.accessibilityIdentifier = "geometry.back"
    back.addAction(UIAction { [weak self] _ in
      self?.view.endEditing(true)
      self?.dismiss(animated: true)
    }, for: .touchUpInside)
    back.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(back)
    let safe = view.safeAreaLayoutGuide
    NSLayoutConstraint.activate([
      canvas.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
      canvas.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
      canvas.topAnchor.constraint(equalTo: safe.topAnchor),
      canvas.bottomAnchor.constraint(equalTo: safe.bottomAnchor),
      back.topAnchor.constraint(equalTo: safe.topAnchor, constant: 5),
      back.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 2),
      back.widthAnchor.constraint(equalToConstant: 44),
      back.heightAnchor.constraint(equalToConstant: 44)
    ])
    loadCanvas()
  }

  private func loadCanvas() {
    guard let url = Bundle.main.url(forResource: "FreeGeometry", withExtension: "html") else {
      assertionFailure("Missing FreeGeometry.html")
      return
    }
    canvas.loadFileURL(url, allowingReadAccessTo: url)
  }

  func webViewWebContentProcessDidTerminate(_ webView: WKWebView) { loadCanvas() }

  #if DEBUG
  func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
    let check = ProcessInfo.processInfo.environment["MATH_GEOMETRY_CHECK"]
    guard check == "1" || check == "triangle" else { return }
    webView.evaluateJavaScript("""
      (() => {
        switchScene('triangle');
        openGhostBar('PE+PF'); confirmGhostBar();
        plotFormula(state.formulas[0].uid);
        runSilentInvariantDiscovery();
        if (\(check == "triangle" ? "true" : "false")) {
          setParamExact('k', 0.5);
          openGhostBar('k*PB+PC'); confirmGhostBar();
          editFormulaInGhost(state.formulas[1].uid);
          setGhostPreset('k*PB+PC'); confirmGhostBar();
          return state.formulas.length;
        }
        switchScene('circle');
        openGhostBar('(PA+PB)/PD'); confirmGhostBar();
        openGhostBar('k*PA+√2/2*PB'); confirmGhostBar();
        plotFormula(state.formulas[1].uid);
        setCompareTarget('fm:'+state.formulas[0].uid);
        toggleTraceMode(); toggleTraceMode();
        setParamExact('k', Math.sqrt(3)/2);
        document.activeElement.blur();
        return [state.scene, state.formulas.length, state.funcMain.label, state.funcCompare.label];
      })()
      """) { value, error in
        print("Geometry check", value ?? "nil", error ?? "ok")
      }
  }
  #endif
}
