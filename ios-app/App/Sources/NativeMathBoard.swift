import UIKit
import CSampiMathCore
import UniformTypeIdentifiers

enum GraphInput {
  static let limit = 2_097_152

  static func valid(_ bytes: Data) -> Bool {
    !bytes.isEmpty && bytes.count <= limit && !bytes.starts(with: [0x50, 0x4b])
  }

  static func read(_ url: URL) -> Data? {
    let scoped = url.startAccessingSecurityScopedResource()
    defer { if scoped { url.stopAccessingSecurityScopedResource() } }
    guard url.isFileURL, let file = try? FileHandle(forReadingFrom: url) else { return nil }
    defer { try? file.close() }
    // Check the open file itself. URL resource values can be stale after a replacement.
    var info = stat()
    if fstat(file.fileDescriptor, &info) == 0 && info.st_size > limit { return nil }
    return try? file.read(upToCount: limit + 1)
  }

  static func decodeCard(_ model: String) -> Data? {
    let bytes = model.utf8
    let count = bytes.count
    guard count > 0, count <= 2_796_204, count % 4 == 0 else { return nil }
    // Foundation checks the alphabet. Check padding placement and unused bits separately.
    let padding = model.hasSuffix("==") ? 2 : (model.hasSuffix("=") ? 1 : 0)
    let body = bytes.dropLast(padding)
    guard count / 4 * 3 - padding <= limit, !body.contains(61) else { return nil }
    if padding > 0 {
      let alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".utf8
      guard let last = body.last, let index = alphabet.firstIndex(of: last),
        alphabet.distance(from: alphabet.startIndex, to: index) % (padding == 2 ? 16 : 4) == 0
      else { return nil }
    }
    return Data(base64Encoded: model)
  }
}

  private final class PlotPress: UILongPressGestureRecognizer {
    var pencil = false
    var shift = false
    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
      shift = event.modifierFlags.contains(.shift)
      pencil = touches.first?.type == .pencil
      super.touchesBegan(touches, with: event)
      if numberOfTouches > 1 { state = .cancelled }
    }
  }

  private final class AlgebraRowCell: UITableViewCell {
    static let reuseID = "AlgebraRow"
    let dotButton = SFDesignTokens.button()
    let gutterLine = UIView()
    let titleLabel = UILabel()
    let eqLabel = UILabel()
    let textStack = UIStackView()
    let beatBadge = SFDesignTokens.button()
    let kebabButton = SFDesignTokens.button()
    var onToggleVisibility: (() -> Void)?

    override init(style: UITableViewCell.CellStyle, reuseIdentifier: String?) {
      super.init(style: style, reuseIdentifier: reuseIdentifier)
      selectionStyle = .none
      backgroundColor = .clear
      gutterLine.isHidden = true
      dotButton.translatesAutoresizingMaskIntoConstraints = false
      dotButton.addAction(UIAction { [weak self] _ in self?.onToggleVisibility?() }, for: .touchUpInside)

      titleLabel.numberOfLines = 1
      titleLabel.lineBreakMode = .byTruncatingMiddle
      eqLabel.font = .monospacedDigitSystemFont(ofSize: 11, weight: .regular)
      eqLabel.textColor = UIColor(red: 0.42, green: 0.45, blue: 0.50, alpha: 1)
      eqLabel.numberOfLines = 1
      eqLabel.lineBreakMode = .byTruncatingMiddle
      textStack.axis = .vertical
      textStack.spacing = 1.5
      textStack.translatesAutoresizingMaskIntoConstraints = false
      textStack.addArrangedSubview(titleLabel)
      textStack.addArrangedSubview(eqLabel)

      beatBadge.showsMenuAsPrimaryAction = true
      beatBadge.isHidden = true
      beatBadge.translatesAutoresizingMaskIntoConstraints = false
      beatBadge.setContentHuggingPriority(.required, for: .horizontal)
      beatBadge.setContentCompressionResistancePriority(.required, for: .horizontal)
      var badgeCfg = UIButton.Configuration.plain()
      badgeCfg.contentInsets = NSDirectionalEdgeInsets(top: 2.5, leading: 6, bottom: 2.5, trailing: 6)
      badgeCfg.background.cornerRadius = 6
      beatBadge.configuration = badgeCfg

      kebabButton.setImage(
        UIImage(systemName: "ellipsis", withConfiguration: UIImage.SymbolConfiguration(pointSize: 12.5, weight: .medium)),
        for: .normal)
      kebabButton.tintColor = UIColor(red: 0.42, green: 0.45, blue: 0.50, alpha: 1)
      kebabButton.showsMenuAsPrimaryAction = true
      kebabButton.translatesAutoresizingMaskIntoConstraints = false

      contentView.addSubview(dotButton)
      contentView.addSubview(gutterLine)
      contentView.addSubview(textStack)
      contentView.addSubview(beatBadge)
      contentView.addSubview(kebabButton)
      NSLayoutConstraint.activate([
        dotButton.leadingAnchor.constraint(equalTo: contentView.leadingAnchor, constant: 10),
        dotButton.topAnchor.constraint(equalTo: contentView.topAnchor),
        dotButton.bottomAnchor.constraint(equalTo: contentView.bottomAnchor),
        dotButton.widthAnchor.constraint(equalToConstant: 26),
        kebabButton.trailingAnchor.constraint(equalTo: contentView.trailingAnchor, constant: -6),
        kebabButton.centerYAnchor.constraint(equalTo: contentView.centerYAnchor),
        kebabButton.widthAnchor.constraint(equalToConstant: 30),
        kebabButton.heightAnchor.constraint(equalToConstant: 36),
        beatBadge.trailingAnchor.constraint(equalTo: kebabButton.leadingAnchor, constant: -2),
        beatBadge.centerYAnchor.constraint(equalTo: contentView.centerYAnchor),
        textStack.leadingAnchor.constraint(equalTo: dotButton.trailingAnchor, constant: 6),
        textStack.trailingAnchor.constraint(lessThanOrEqualTo: beatBadge.leadingAnchor, constant: -4),
        textStack.centerYAnchor.constraint(equalTo: contentView.centerYAnchor),
      ])
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }
  }

  final class NativeMathBoard: UIViewController, UITextFieldDelegate, UIGestureRecognizerDelegate,
    UITableViewDelegate, UITableViewDataSource, UIDocumentPickerDelegate, UIPencilInteractionDelegate
  {
    func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
      if gestureRecognizer is UIPinchGestureRecognizer || gestureRecognizer is UIPanGestureRecognizer {
        return pencilPress == nil
      }
      return true
    }

    func gestureRecognizer(
      _ gestureRecognizer: UIGestureRecognizer,
      shouldRecognizeSimultaneouslyWith otherGestureRecognizer: UIGestureRecognizer
    ) -> Bool {
      gestureRecognizer is PlotPress || otherGestureRecognizer is PlotPress
    }

    // MARK: - Public Host / Demo Hooks
    typealias CardWriter = (MathCardPayload, @escaping (String) -> Void) -> Void
    struct NativeMathProjectionInput: Sendable {
      let graphData: Data
      let size: CGSize
      let center: CGPoint
      let zoom: Double
      let theme: MathPaperTheme
    }
    var prepareCard: ((Bool) -> CardWriter?)?
    var undoCard: (() -> String)?
    var onFileReplacement: (() -> Void)?
    var cardSource: (() -> String?)?
    var useDebugSandboxFile = false
    private enum DocumentPickerMode {
      case open
      case export(URL)
    }
    private var activePickerMode: DocumentPickerMode?

    // MARK: - Sampi Ecosystem Liquid Glass Theme (aligned with sampimath 412ab10)
    private var paperTheme: MathPaperTheme = .pureWhite

    private var focusMode = false

    private var isDarkTheme: Bool { paperTheme.isDark }
    private var ink: UIColor {
      isDarkTheme ? UIColor(red: 0.953, green: 0.957, blue: 0.965, alpha: 1) : UIColor(red: 0.067, green: 0.094, blue: 0.153, alpha: 1)
    }
    private var ink2: UIColor {
      isDarkTheme ? UIColor(red: 0.820, green: 0.835, blue: 0.859, alpha: 1) : UIColor(red: 0.216, green: 0.255, blue: 0.318, alpha: 1)
    }
    private var ink3: UIColor {
      isDarkTheme ? UIColor(red: 0.612, green: 0.639, blue: 0.686, alpha: 1) : UIColor(red: 0.420, green: 0.447, blue: 0.502, alpha: 1)
    }
    private var accent: UIColor {
      SFDesignTokens.brandAccent.resolvedColor(with: traitCollection)
    }
    private var accentSoft: UIColor {
      isDarkTheme ? UIColor(red: 0.251, green: 0.612, blue: 1.0, alpha: 0.20) : UIColor(red: 0, green: 0.478, blue: 1.0, alpha: 0.11)
    }
    private var violetInk: UIColor {
      isDarkTheme ? UIColor(red: 0.655, green: 0.545, blue: 0.980, alpha: 1) : UIColor(red: 0.427, green: 0.157, blue: 0.851, alpha: 1)
    }
    private var violetSoft: UIColor {
      isDarkTheme ? UIColor(red: 0.655, green: 0.545, blue: 0.980, alpha: 0.22) : UIColor(red: 0.490, green: 0.230, blue: 0.930, alpha: 0.10)
    }
    private let chromeManager = SMBoardChrome()
    private let gridHaptic = UISelectionFeedbackGenerator()
    private var lastSnappedGrid: CGPoint?
    private var lastReadingKey = ""
    private var actionFill: UIColor {
      isDarkTheme ? UIColor(red: 0.251, green: 0.612, blue: 1.0, alpha: 1) : UIColor(red: 0.114, green: 0.153, blue: 0.231, alpha: 1)
    }
    private var onActionFill: UIColor {
      isDarkTheme ? UIColor(red: 0.114, green: 0.153, blue: 0.231, alpha: 1) : .white
    }
    private var danger: UIColor {
      isDarkTheme ? UIColor(red: 1.0, green: 0.412, blue: 0.380, alpha: 1) : UIColor(red: 0.800, green: 0.141, blue: 0.141, alpha: 1)
    }
    private var hairlineWidth: CGFloat {
      1.0 / max(traitCollection.displayScale, 1.0)
    }
    private var hairline: UIColor {
      isDarkTheme ? UIColor.white.withAlphaComponent(0.10) : UIColor.black.withAlphaComponent(0.08)
    }
    private var cardBg: UIColor {
      isDarkTheme ? UIColor(red: 0.137, green: 0.149, blue: 0.173, alpha: 1) : .white
    }
    private var subtleBg: UIColor {
      isDarkTheme ? UIColor.white.withAlphaComponent(0.08) : UIColor(red: 0.925, green: 0.933, blue: 0.922, alpha: 1)
    }
    private var hoverBg: UIColor {
      isDarkTheme ? UIColor.white.withAlphaComponent(0.11) : UIColor(red: 0.937, green: 0.945, blue: 0.953, alpha: 1)
    }
    private var pillBg: UIColor {
      isDarkTheme ? UIColor(red: 0.110, green: 0.122, blue: 0.145, alpha: 0.82) : UIColor.white.withAlphaComponent(0.84)
    }
    private var shadowInk: UIColor {
      UIColor(red: 0.059, green: 0.090, blue: 0.161, alpha: 1)
    }
    private var statusDark: UIColor { UIColor(red: 0.059, green: 0.090, blue: 0.165, alpha: 0.91) }

    private var isEditingTextInput: Bool {
      [expression, input, filter, amountField, noteField].contains { $0.isFirstResponder }
    }

    private func optionKey(_ presses:Set<UIPress>,down:Bool) {
      if presses.contains(where: { $0.key?.keyCode == .keyboardLeftAlt || $0.key?.keyCode == .keyboardRightAlt }) {
        session.exec(["action":"peek","enabled":down])
        plot.refresh()
      }
    }

    override func pressesBegan(_ presses:Set<UIPress>,with event:UIPressesEvent?) {
      optionKey(presses,down:true)
      if presses.contains(where: { $0.key?.keyCode == .keyboardF5 }) && !isEditingTextInput { toggleShow(); return }
      super.pressesBegan(presses,with:event)
    }
    override func pressesEnded(_ presses:Set<UIPress>,with event:UIPressesEvent?) {
      optionKey(presses,down:false)
      super.pressesEnded(presses,with:event)
    }
    override func pressesCancelled(_ presses:Set<UIPress>,with event:UIPressesEvent?) {
      optionKey(presses,down:false)
      super.pressesCancelled(presses,with:event)
    }

    override var keyCommands: [UIKeyCommand]? {
      var cmds = [
        UIKeyCommand(title: "撤销", action: #selector(shortcutUndo), input: "z", modifierFlags: .command),
        UIKeyCommand(title: "重做", action: #selector(shortcutRedo), input: "z", modifierFlags: [.command, .shift]),
        UIKeyCommand(title: "保存工程", action: #selector(shortcutSave), input: "s", modifierFlags: .command),
        UIKeyCommand(title: "打开工程", action: #selector(shortcutOpen), input: "o", modifierFlags: .command),
      ]
      if focusMode || isEditingTextInput || !picks.isEmpty || attachingNode != nil {
        let esc = UIKeyCommand(input: UIKeyCommand.inputEscape, modifierFlags: [], action: #selector(handleEscapeKey))
        esc.discoverabilityTitle = isEditingTextInput ? "退出输入" : (focusMode ? "退出专注" : "取消草稿")
        cmds.append(esc)
      }
      return cmds + classroomKeys()
    }

    @objc private func shortcutUndo() { if !isEditingTextInput { undoEdit() } }
    @objc private func shortcutRedo() { if !isEditingTextInput { redoEdit() } }
    @objc private func shortcutSave() { save() }
    @objc private func shortcutOpen() { reopen() }
    @objc private func handleEscapeKey() {
      if !editor.isHidden { closeExpression(); return }
      if isEditingTextInput { view.endEditing(true); return }
      if focusMode { exitFocusMode(); return }
      if !picks.isEmpty || attachingNode != nil {
        picks.removeAll()
        attachingNode = nil
        _ = exec(["action": "clear_draft"])
        syncStatusBar()
        plot.refresh()
      }
    }

    // MARK: - Core State
    private let plot = PlotSurface(frame: .zero, device: nil)
    private var session: MathSession { plot.session }
    private let storage = DispatchQueue(label: "dev.sampimath.files")
    private var url: URL {
      FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
        .appendingPathComponent("NativeMath-Debug.sfgraph")
    }
    private var exportID = UUID()
    private var importID = UUID()
    private var pendingFit = false

    private struct Parameter {
      let name: String
      let value, low, high, step: Double
    }
    private var parameters: [Parameter] = []
    private var selectedParameter = 0
    private var sliding = false
    private var driver = 0
    private var orbiting = false
    private var clock: CADisplayLink? { didSet { plot.animate(.track, active: clock != nil) } }
    private var started: CFTimeInterval?

    private var selectedTool = "move"
    private var cachedAnchor: CGPoint?
    private var picks: [[String: Any]] = [] { didSet { cachedAnchor = nil } }
    private var penPoints: [[Double]] = []
    private var attachingNode: Int?
    private var showExtraTools = false
    private var pencilPick: BoardFields?
    private let constructionPalette = ConstructionPalette()
    private var autoMark = true
    private var compassMode = 0
    private var selectedKey: String?
    private var slot: Int32 = -1

    private var curvesState: [[String: Any]] = []
    private var nodesState: [[String: Any]] = []
    private var showGrid = true
    private var showAxes = true
    private var snapGrid = false
    private var autoSnapEnabled = true
    private var draggingFreePoint = false
    private var canScalePolygon = false
    private var circleDriver = false
    private var pencilPress: PlotPress?
    private var pendingThumb: CGPoint?
    private var fingerDrawing = false
    private var thumbConsumed = false
    private var thumbDown = false
    private var pencilHoverLocation: CGPoint?
    private let shiftBadge = UILabel()
    private var shiftHeld: Bool { thumbDown && pencilPress != nil }
    private var angleDeg = false
    private var canUndo = false
    private var canRedo = false
    // m10: sketch/construction layer & director mode (off | author | present)
    private var drawLayer = "formal"
    private var constructionVis = "visible"
    private var directorEnabled = false
    private var directorMode = "off" // "off" | "author" | "present"
    private var onlyThisBeat = false
    private var directorAutoDimming = true
    private var directorDirty = false
    private var directorBeat = 0
    private var directorBeats: [[String: Any]] = []
    private var pinnedFormulas: [[String: Any]] = []
    private let stage = BoardStage()
    private let formulas = GeometryFormulas()
    private let scan = BoardScan()
    private let presentBar = UIStackView()
    private let sketchButton = UIButton(type: .system)
    private let visibilityButton = UIButton(type: .system)
    private let formulaButton = UIButton(type: .system)
    private let edge = UIView()
    private let divider = UIView()
    private let laser = UIView()
    private let readingPill = SampiGlassPillView()
    private let reading = UILabel()
    private let editor = UIStackView()
    private let expression = UITextField()
    private let feedback = UILabel()
    private var editingID: String?
    private var selectedMetrics = [String]()
    private var addingMetric = false
    private var overlaysHidden = false
    private var split: CGFloat = 0.62
    private var peek: String?
    private var lastBeat: String?
    private var revealLink: CADisplayLink? { didSet { plot.animate(.reveal, active: revealLink != nil) } }
    private var revealStart = 0.0
    private var presentingBeat: Bool { directorEnabled && directorMode == "present" }
    private var hud = BoardHUD()
    private let restoreBeatPill = SFDesignTokens.button()

    // UI v2: Unified Top-Center Workspace Mode Switcher (2D | 3D | 自由表达式)
    private var workspaceMode = "2d" // "2d" | "3d" | "dyn"

    private lazy var geometryLab = FreeGeometryController(session: session) { [weak self] in self?.setWorkspaceMode("2d"); self?.plot.refresh() }
    private var embeddedLabVC: UIViewController?

    // UI v2: Live Author-While-Drawing (边画边导) quick strip

    private let directorCaptureBtn = SFDesignTokens.button()
    private let directorModeToggleBtn = SFDesignTokens.button()
    // m11: exact symbolic values & synchronized derivative dual viewport
    private var exactLabels = false
    private var dualView = false
    private var dualViewCurve = 0
    private var derivOrder = 1
    private var continuityTracking = true
    private var derivCursorX: Double?
    private var commandCatalog: [[String: String]] = []
    private let cmdSuggestScroll = UIScrollView()
    private let cmdSuggestStack = UIStackView()

    private let directorBar = UIStackView()
    private let directorPrevBtn = SFDesignTokens.button()
    private let directorTextStack = UIStackView()
    private let directorTitleLabel = UILabel()
    private let directorSubLabel = UILabel()
    private let directorDotsStack = UIStackView()
    private let directorNextBtn = SFDesignTokens.button()
    private let directorCloseBtn = SFDesignTokens.button()



    private let layersScroll = UIScrollView()
    private let layersStack = UIStackView()

    private let derivGrabber = UIView()
    private let derivTopLine = UIView()
    private let derivPanel = UIView()
    private let derivHeader = UIStackView()
    private let derivCurveBtn = SFDesignTokens.button()
    private let derivOrderBtn = SFDesignTokens.button()
    private let derivTitleLabel = UILabel()
    private let derivReadoutLabel = UILabel()
    private let derivCloseBtn = SFDesignTokens.button()
    private let derivSurface = DerivPlotSurface()

    private var panelWidth: CGFloat = 342
    private var initialWidth: CGFloat = 294
    private var narrow = false
    private var ignoringPress = false
    private var collapsed = true
    private var activeTab = 0 // 0=代数, 1=工具, 2=图层
    private var toolPage: Bool {
      get { activeTab == 1 }
      set { activeTab = newValue ? 1 : 0 }
    }
    private var folded: Bool?

    private var dragStartScreen = CGPoint.zero
    private var dragMoved = false
    private var savedCenter = CGPoint.zero
    private var anchor = CGPoint.zero
    private var zoomStart = 1.0

    // MARK: - Value Table State
    private var vtCurveIndex: Int?
    private var vtColorHex = "#2563eb"
    private var vtRows: [[Any]] = []

    // MARK: - Views
    private let topLeft = UIStackView()
    private let brandLogoBtn = SFDesignTokens.button()

    private let topRight = UIStackView()
    private let undoTopBtn = SFDesignTokens.button()
    private let redoTopBtn = SFDesignTokens.button()
    private let focusTopBtn = SFDesignTokens.button()
    private let settingsTopBtn = SFDesignTokens.button()
    private let toggleDockBtn = SFDesignTokens.button(type: .custom)
    private let focusExitPill = SFDesignTokens.button()
    private weak var brandPanel: SMBrandPopoverView?
    private let tabContainer = UIView()
    private var tabContainerHeight: NSLayoutConstraint!
    private var pagesTopConstraint: NSLayoutConstraint!
    private let entryWrap = UIView()
    private let entryRow = UIStackView()
    private let keyStrip = UIStackView()
    private var sepViews: [UIView] = []
    private var hairlineViews: [UIView] = []
    private let selectionMath = SMSelectionMathBar()
    private let selectionStyle = SMSelectionStyleBar()
    private var selectionState: SelectionBarState?
    private let statusBar = UIStackView()
    private let pauseStatusBtn = SFDesignTokens.button()
    private let settingWrap = UIStackView()
    private let unitLabel = UILabel()
    private let amountField = UITextField()
    private let noteField = UITextField()
    private let progressLabel = UILabel()
    private let hint = UILabel()
    private let stepBackBtn = SFDesignTokens.button()
    private let doneBtn = SFDesignTokens.button()
    private let cancelBtn = SFDesignTokens.button()


    private let dock = UIStackView()
    private let dockHandle = UIView()
    private let pages = UIStackView()
    private let tabUnderline = UIView()
    private let algebra = UIStackView()
    private let parameterBar = UIStackView()
    private let parameterButton = SFDesignTokens.button()
    private let slider = UISlider()
    private let rangeBtn = SFDesignTokens.button()
    private let playback = SFDesignTokens.button()
    private let motion = UIStackView()
    private let orbitButton = SFDesignTokens.button()
    private let driverButton = SFDesignTokens.button()
    private let phaseLabel = UILabel()
    private let locusButton = SFDesignTokens.button()
    private let objects = UITableView(frame: .zero, style: .grouped)
    // Store original curve-first indices so a layer change never renumbers engine keys.
    private var algebraSections: [[Int]] = [[], []]
    private let selector = SFDesignTokens.button()
    private let input = UITextField()
    private let probeBar = UIStackView()
    private let probe = UITextField()
    private let readout = UILabel()
    private let propertiesBtn = SFDesignTokens.button()

    private let vtPanel = UIStackView()
    private let vtTitle = UILabel()
    private let vtStart = UITextField()
    private let vtEnd = UITextField()
    private let vtStep = UITextField()
    private let vtTable = UITableView(frame: .zero, style: .plain)

    private let palette = UIStackView()
    private let filter = UITextField()
    private let groups = UIStackView()
    private let mathKeypad = SMMathKeypadView()
    private var keys: UIStackView { mathKeypad.keys }
    private var foldKey: UIButton { mathKeypad.foldKey }
    private var keyHeight: NSLayoutConstraint! { mathKeypad.keyHeight }

    @MainActor private final class ClockTarget: NSObject {
      weak var owner: NativeMathBoard?
      @objc func step(_ link: CADisplayLink) {
        guard let owner else {
          link.invalidate()
          return
        }
        owner.advance(link)
      }
    }

    // MARK: - Helpers
    private func control(
      _ title: String, _ icon: UIImage? = nil, _ width: CGFloat = 0,
      _ action: @escaping (NativeMathBoard) -> Void
    ) -> UIButton {
      let b = SFDesignTokens.button()
      b.setTitle(title, for: .normal)
      b.titleLabel?.font = .systemFont(ofSize: 12.5, weight: .medium)
      b.titleLabel?.adjustsFontSizeToFitWidth = true
      b.titleLabel?.minimumScaleFactor = 0.72
      b.setTitleColor(ink2, for: .normal)
      b.tintColor = ink2
      if let icon {
        b.setImage(icon, for: .normal)
        if !title.isEmpty { b.setTitle(" " + title, for: .normal) }
      }
      if width > 0 { b.widthAnchor.constraint(equalToConstant: width).isActive = true }
      b.layer.cornerRadius = 6
      b.addAction(UIAction { [weak self] _ in if let self { action(self) } }, for: .touchUpInside)
      return b
    }

    private func sfControl(
      _ title: String, _ symbol: String, _ width: CGFloat = 0,
      _ action: @escaping (NativeMathBoard) -> Void
    ) -> UIButton {
      let img = UIImage(
        systemName: symbol,
        withConfiguration: UIImage.SymbolConfiguration(pointSize: 13.5, weight: .medium))
      return control(title, img, width, action)
    }

    private func mark(_ b: UIButton, _ on: Bool) {
      b.backgroundColor = on ? accentSoft : .clear
      b.tintColor = on ? accent : ink2
      b.setTitleColor(b.tintColor, for: .normal)
      b.isSelected = on
      if on {
        b.accessibilityTraits.insert(.selected)
      } else {
        b.accessibilityTraits.remove(.selected)
      }
    }

    private func attachGlassBackdrop(to host: UIView, cornerRadius: CGFloat, interactive: Bool = true) {
      chromeManager.attachGlass(
        to: host, cornerRadius: cornerRadius, interactive: interactive,
        isDark: isDarkTheme, hairline: hairline, hairlineWidth: hairlineWidth)
    }

    private func updateGlassBackdrop(for host: UIView) {
      chromeManager.updateGlass(
        for: host, isDark: isDarkTheme, hairline: hairline, hairlineWidth: hairlineWidth)
    }

    private func makePill(_ s: UIStackView, interactive: Bool = true) {
      chromeManager.configurePill(
        s, interactive: interactive, in: view,
        isDark: isDarkTheme, hairline: hairline, hairlineWidth: hairlineWidth)
    }

    private func hudSep() -> UIView {
      let v = UIView()
      v.backgroundColor = hairline
      v.translatesAutoresizingMaskIntoConstraints = false
      v.widthAnchor.constraint(equalToConstant: 1).isActive = true
      v.heightAnchor.constraint(equalToConstant: 16).isActive = true
      sepViews.append(v)
      return v
    }

    private func hairlineView() -> UIView {
      let v = UIView()
      v.backgroundColor = hairline
      v.heightAnchor.constraint(equalToConstant: hairlineWidth).isActive = true
      hairlineViews.append(v)
      return v
    }


    override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
      super.traitCollectionDidChange(previousTraitCollection)
      guard isViewLoaded else { return }
      let styleChanged = traitCollection.userInterfaceStyle != previousTraitCollection?.userInterfaceStyle
      let contrastChanged = traitCollection.accessibilityContrast != previousTraitCollection?.accessibilityContrast
      let scaleChanged = traitCollection.displayScale != previousTraitCollection?.displayScale
      guard styleChanged || contrastChanged || scaleChanged else { return }

      applyThemeColors()
      refreshTools()
      objects.reloadData()
    }

    @objc private func accessibilityDidChange() {
      applyThemeColors()
    }

    private func applyThemeColors() {
      view.backgroundColor = paperTheme.bgColor
      view.tintColor = accent
      plot.paperTheme = paperTheme

      for p in [topLeft, topRight, directorBar, selectionMath, selectionStyle, editor, presentBar, dock, derivPanel, scan] {
        updateGlassBackdrop(for: p)
      }
      derivTopLine.isHidden = true
      derivGrabber.backgroundColor = ink3.withAlphaComponent(0.45)
      derivHeader.backgroundColor = .clear
      derivReadoutLabel.textColor = ink2
      derivTitleLabel.textColor = .label
      formulas.applyTheme(isDark: isDarkTheme, paperColor: paperTheme.bgColor)
      syncSelectionBars()
      updateGlassBackdrop(for: focusExitPill)
      readingPill.applyMaterial(
        solidColor: isDarkTheme ? UIColor(red: 0.137, green: 0.149, blue: 0.173, alpha: 1) : .white,
        borderColor: hairline, borderWidth: hairlineWidth, shadowOpacity: isDarkTheme ? 0.28 : 0.07,
        interactive: true)
      reading.textColor = ink
      focusExitPill.setTitleColor(ink, for: .normal)
      focusExitPill.tintColor = accent

      for v in sepViews { v.backgroundColor = hairline }
      for v in hairlineViews { v.backgroundColor = hairline }

      tabContainer.isOpaque = false
      tabContainer.backgroundColor = .clear
      pages.backgroundColor = isDarkTheme ? UIColor.white.withAlphaComponent(0.08) : UIColor.black.withAlphaComponent(0.05)
      pages.layer.cornerRadius = 18
      pages.layer.cornerCurve = .continuous
      tabUnderline.isHidden = true
      objects.backgroundColor = .clear
      objects.separatorColor = hairline
      entryWrap.backgroundColor = .clear
      entryRow.backgroundColor = isDarkTheme ? UIColor.white.withAlphaComponent(0.08) : UIColor(red: 0.937, green: 0.945, blue: 0.953, alpha: 1)
      entryRow.layer.borderWidth = 0
      layersScroll.backgroundColor = .clear
      input.textColor = ink
      selector.setTitleColor(ink2, for: .normal)
      probeBar.backgroundColor = subtleBg
      readout.textColor = ink
      propertiesBtn.setTitleColor(ink2, for: .normal)
      propertiesBtn.tintColor = ink2
      parameterBar.backgroundColor = .clear
      parameterButton.setTitleColor(ink, for: .normal)
      slider.minimumTrackTintColor = accent
      playback.tintColor = accent
      rangeBtn.backgroundColor = subtleBg
      rangeBtn.setTitleColor(ink2, for: .normal)
      rangeBtn.layer.borderColor = hairline.cgColor
      vtPanel.backgroundColor = cardBg
      vtTitle.textColor = ink
      vtTable.layer.borderColor = hairline.cgColor
      filter.backgroundColor = cardBg
      filter.textColor = ink
      mathKeypad.applyTheme(
        isDark: isDarkTheme,
        ink: ink, ink2: ink2, ink3: ink3,
        cardBg: cardBg, hoverBg: hoverBg,
        actionFill: actionFill, onActionFill: onActionFill)
      brandPanel?.update(brandState)

      undoTopBtn.tintColor = ink2
      redoTopBtn.tintColor = ink2
      focusTopBtn.tintColor = focusMode ? accent : ink2
      settingsTopBtn.tintColor = ink2
      syncFormulaButtonColor()

      if let doneKey = entryRow.arrangedSubviews.last as? UIButton {
        doneKey.backgroundColor = SFDesignTokens.primaryFill
        doneKey.tintColor = .white
        doneKey.setTitleColor(.white, for: .normal)
      }
      selectTab(activeTab)
      refreshDisplay()
      view.setNeedsLayout()
    }

    @objc private func exitFocusMode() {
      guard focusMode else { return }
      focusMode = false
      applyThemeColors()
    }

    // MARK: - Status Bar & Settings
    override var prefersStatusBarHidden: Bool {
      SMDisplayPreferences.isStatusBarHidden()
    }

    override var preferredStatusBarUpdateAnimation: UIStatusBarAnimation {
      .fade
    }

    @objc private func statusBarPreferenceDidChange() {
      setNeedsStatusBarAppearanceUpdate()
      view.setNeedsLayout()
    }

    @objc private func refreshBrandLogo() {
      let name = UIApplication.shared.alternateIconName
      let icon = SMAppIconOption.allCases.first { $0.alternateIconName == name } ?? .obsidian
      guard let image = icon.preview() ?? SMAppIconOption.obsidian.preview() else { return }
      let bounds = CGRect(x: 0, y: 0, width: 28, height: 28)
      let logo = UIGraphicsImageRenderer(size: bounds.size).image { _ in
        UIBezierPath(roundedRect: bounds, cornerRadius: 7).addClip()
        image.draw(in: bounds)
      }
      brandLogoBtn.setImage(logo.withRenderingMode(.alwaysOriginal), for: .normal)
    }

    func presentAppSettings() {
      guard presentedViewController == nil else { return }
      let vc = SMAppSettingsViewController(hostWindow: view.window)
      vc.onPrecisionChange = { [weak self] in
        self?.hud.refresh(fast: false)
        self?.syncSelectionBars()
        self?.checkExpression()
      }
      present(vc, animated: true)
    }

    func present3DLab() {
      setWorkspaceMode("3d")
    }

    func presentDynLab() {
      setWorkspaceMode("dyn")
    }

    func setWorkspaceMode(_ mode: String) {
      pause()
      view.endEditing(true)
      let target = ["geometry","3d","dyn"].contains(mode) ? mode : "2d"
      guard workspaceMode != target || (target != "2d" && embeddedLabVC == nil) else { return }
      workspaceMode = target
      if let old = embeddedLabVC {
        old.willMove(toParent: nil)
        old.view.removeFromSuperview()
        old.removeFromParent()
        embeddedLabVC = nil
      }
      if target == "geometry" {
        addChild(geometryLab)
        stage.canvas.addSubview(geometryLab.view)
        geometryLab.didMove(toParent: self)
        embeddedLabVC = geometryLab
      } else if target == "3d" {
        let vc = SM3DSheetViewController { [weak self] payload in self?.exec(payload) }
        vc.embedded = true
        addChild(vc)
        stage.canvas.addSubview(vc.view)
        vc.didMove(toParent: self)
        embeddedLabVC = vc
      } else if target == "dyn" {
        var drivers: [SMDynLabViewController.DriverOption] = []
        var tokens: [SMDynLabViewController.TokenOption] = []
        for n in nodesState {
          guard let idx = n["index"] as? Int else { continue }
          let kind = n["type"] as? String ?? ""
          let rawName = (n["name"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
          let name = rawName.isEmpty ? "n\(idx)" : rawName
          if kind == "onObject" || kind == "glider" || kind == "curvePoint" || (n["isDriver"] as? Bool == true) {
            drivers.append(.init(index: idx, name: name))
          }
          if let m = n["metric"] as? Double, m.isFinite {
            let dim: String
            if kind == "angle" { dim = "angle" }
            else if kind.contains("area") || kind == "polygon" || kind == "circle" { dim = "area" }
            else if kind == "segment" || kind == "distance" || kind == "arrow" || kind == "arc" { dim = "length" }
            else { dim = "scalar" }
            tokens.append(.init(nodeIndex: idx, name: name, dim: dim, value: m))
          }
        }
        let vc = SMDynLabViewController(
          drivers: drivers,
          tokens: tokens,
          paramNames: parameters.map(\.name),
          paramVals: parameters.map(\.value)
        ) { [weak self] payload in self?.exec(payload) }
        vc.embedded = true
        vc.onPinned = { [weak self] in self?.updateMenu() }
        addChild(vc)
        stage.canvas.addSubview(vc.view)
        vc.didMove(toParent: self)
        embeddedLabVC = vc
      }
      updateMenu()
      view.setNeedsLayout()
    }


    // MARK: - Lifecycle
    override func viewDidLoad() {
      super.viewDidLoad()
      overrideUserInterfaceStyle = .light
      NotificationCenter.default.addObserver(self, selector: #selector(accessibilityDidChange), name: UIAccessibility.reduceTransparencyStatusDidChangeNotification, object: nil)
      NotificationCenter.default.addObserver(self, selector: #selector(accessibilityDidChange), name: UIAccessibility.darkerSystemColorsStatusDidChangeNotification, object: nil)
      NotificationCenter.default.addObserver(self, selector: #selector(statusBarPreferenceDidChange), name: .smStatusBarPreferenceDidChange, object: nil)
      buildLayout()
      applyThemeColors()
      plot.failure = { [weak self] in self?.setHint($0) }
      do { try plot.configure() } catch { setHint(error.localizedDescription) }
      plot.isMultipleTouchEnabled = true
      let fingers = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
      for type in [UITouch.TouchType.pencil, .direct, .indirectPointer] {
        let press = PlotPress(target: self, action: #selector(routePress(_:)))
        press.allowedTouchTypes = [NSNumber(value: type.rawValue)]
        press.minimumPressDuration = 0
        press.allowableMovement = 10000
        press.delegate = self
        plot.addGestureRecognizer(press)
      }
      let pan = UIPanGestureRecognizer(target: self, action: #selector(pan))
      pan.minimumNumberOfTouches = 2
      pan.allowedTouchTypes = fingers
      plot.addGestureRecognizer(pan)
      pan.delegate = self
      let pinch = UIPinchGestureRecognizer(target: self, action: #selector(pinch))
      pinch.delegate = self
      pinch.allowedTouchTypes = fingers
      plot.addGestureRecognizer(pinch)
      shiftBadge.isUserInteractionEnabled = false
      shiftBadge.backgroundColor = .systemBlue
      shiftBadge.textColor = .white
      shiftBadge.font = .monospacedDigitSystemFont(ofSize: 13, weight: .semibold)
      shiftBadge.textAlignment = .center
      shiftBadge.layer.cornerRadius = 14
      shiftBadge.clipsToBounds = true
      shiftBadge.isHidden = true
      stage.micro.addSubview(shiftBadge)
      let pointer = UIHoverGestureRecognizer(target: self, action: #selector(hover))
      pointer.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.indirectPointer.rawValue)]
      plot.addGestureRecognizer(pointer)
      let pencil = UIHoverGestureRecognizer(target: self, action: #selector(pencilHover(_:)))
      pencil.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.pencil.rawValue)]
      plot.addGestureRecognizer(pencil)
      constructionPalette.preview = { [weak self] in self?.previewConstruction($0, $1) }
      let threeFingerTap = UITapGestureRecognizer(target: self, action: #selector(multiTap(_:)))
      threeFingerTap.numberOfTouchesRequired = 3
      threeFingerTap.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
      plot.addGestureRecognizer(threeFingerTap)
      let twoFingerTap = UITapGestureRecognizer(target: self, action: #selector(multiTap(_:)))
      twoFingerTap.allowedTouchTypes = threeFingerTap.allowedTouchTypes
      twoFingerTap.numberOfTouchesRequired = 2
      twoFingerTap.cancelsTouchesInView = false
      plot.addGestureRecognizer(twoFingerTap)
      twoFingerTap.require(toFail: threeFingerTap)
      let blankTap = UITapGestureRecognizer(target: self, action: #selector(doubleTapBlank(_:)))
      blankTap.numberOfTapsRequired = 2
      blankTap.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
      blankTap.cancelsTouchesInView = false
      plot.addGestureRecognizer(blankTap)
      let pencilInteraction = UIPencilInteraction()
      pencilInteraction.delegate = self
      view.addInteraction(pencilInteraction)
      NotificationCenter.default.addObserver(
        self, selector: #selector(pause), name: UIApplication.willResignActiveNotification, object: nil)
      updateMenu()
      syncStatusBar()
    }


    override func viewWillDisappear(_ animated: Bool) {
      super.viewWillDisappear(animated)
      stopReveal()

      invalidateExport()
      resetDraft()
    }

    func invalidateExport() {
      exportID = UUID()
      importID = UUID()
      if case .export(let dir) = activePickerMode {
        try? FileManager.default.removeItem(at: dir)
        activePickerMode = nil
      }
    }

    func setHostVisible(_ visible: Bool) {
      if !visible {

        pause()
      } else {

        plot.refresh()
      }
    }

    var projectionRevision: UInt64 {
      var hash: UInt64 = 14_695_981_039_346_656_037
      func mix(_ value: UInt64) {
        hash ^= value
        hash &*= 1_099_511_628_211
      }
      mix(session.revision)
      mix(Double(plot.centerWorld.x).bitPattern)
      mix(Double(plot.centerWorld.y).bitPattern)
      mix(plot.zoom.bitPattern)
      mix(UInt64(max(0, Int(plot.bounds.width.rounded()))))
      mix(UInt64(max(0, Int(plot.bounds.height.rounded()))))
      mix(UInt64(MathPaperTheme.allCases.firstIndex(of: paperTheme) ?? 0))
      return hash == 0 ? 1 : hash
    }

    func captureProjectionInput(targetSize: CGSize) -> NativeMathProjectionInput? {
      guard let data = session.snapshot() else { return nil }
      let sourceSize: CGSize
      if plot.bounds.width > 1 && plot.bounds.height > 1 {
        sourceSize = plot.bounds.size
      } else if targetSize.width > 1 && targetSize.height > 1 {
        sourceSize = targetSize
      } else {
        return nil
      }
      let boundedTarget = (targetSize.width > 1 && targetSize.height > 1) ? targetSize : sourceSize
      let maxEdge: CGFloat = 1920
      let fitScale = min(boundedTarget.width / sourceSize.width, boundedTarget.height / sourceSize.height)
      let clampedScale = min(fitScale, maxEdge / max(sourceSize.width, sourceSize.height))
      let renderW = max(1, (sourceSize.width * clampedScale).rounded())
      let renderH = max(1, (sourceSize.height * clampedScale).rounded())
      let renderSize = CGSize(width: renderW, height: renderH)
      let renderZoom = max(1, plot.zoom * Double(renderSize.width / sourceSize.width))
      return NativeMathProjectionInput(
        graphData: data,
        size: renderSize,
        center: plot.centerWorld,
        zoom: renderZoom,
        theme: paperTheme
      )
    }

    nonisolated static func renderProjectionImage(_ input: NativeMathProjectionInput) -> UIImage? {
      MathCardPayload.renderProjectionImage(
        input.graphData, size: input.size, center: input.center, zoom: input.zoom, theme: input.theme)
    }

    // MARK: - Build UI
    private func buildLayout() {
      plot.isAccessibilityElement = true
      plot.accessibilityIdentifier = "plot"
      plot.accessibilityLabel = "数学画板"
      constructionPalette.playing = { [weak self] active in self?.plot.animate(.fold, active: active) }
      plot.onRenderSync = { [weak self] in
        guard let self else { return }
        if self.plot.dragging || self.orbiting || self.sliding { self.hud.refresh(fast:true) }
        self.updateLaser()
      }
      view.addSubview(plot)

      // m10: Keynote-Calm Director Mode Presenter Pill (two-line + progress dots!)
      makePill(directorBar, interactive: true)
      directorBar.spacing = 4
      directorBar.alignment = .center
      directorBar.isHidden = true
      directorPrevBtn.setImage(UIImage(systemName: "chevron.left", withConfiguration: UIImage.SymbolConfiguration(pointSize: 14, weight: .medium)), for: .normal)
      directorPrevBtn.tintColor = ink
      directorPrevBtn.layer.cornerRadius = 18
      directorPrevBtn.layer.cornerCurve = .continuous
      directorPrevBtn.widthAnchor.constraint(equalToConstant: 36).isActive = true
      directorPrevBtn.heightAnchor.constraint(equalToConstant: 36).isActive = true
      directorPrevBtn.accessibilityLabel = "上一步"
      directorPrevBtn.addAction(UIAction { [weak self] _ in
        guard let self, self.exec(["action": "director_step", "delta": -1]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
      }, for: .touchUpInside)

      directorTextStack.axis = .vertical
      directorTextStack.alignment = .center
      directorTextStack.spacing = 1
      directorTitleLabel.font = .systemFont(ofSize: 13, weight: .semibold)
      directorTitleLabel.textColor = ink
      directorTitleLabel.textAlignment = .center
      directorTitleLabel.numberOfLines = 1
      directorTitleLabel.lineBreakMode = .byTruncatingTail
      directorSubLabel.font = .systemFont(ofSize: 10, weight: .regular)
      directorSubLabel.textColor = ink2
      directorSubLabel.textAlignment = .center
      directorSubLabel.numberOfLines = 1
      directorSubLabel.lineBreakMode = .byTruncatingTail
      directorTextStack.addArrangedSubview(directorTitleLabel)
      directorTextStack.addArrangedSubview(directorSubLabel)

      directorDotsStack.axis = .horizontal
      directorDotsStack.spacing = 2
      directorDotsStack.alignment = .center

      directorNextBtn.setImage(UIImage(systemName: "chevron.right", withConfiguration: UIImage.SymbolConfiguration(pointSize: 14, weight: .medium)), for: .normal)
      directorNextBtn.tintColor = ink
      directorNextBtn.layer.cornerRadius = 18
      directorNextBtn.layer.cornerCurve = .continuous
      directorNextBtn.widthAnchor.constraint(equalToConstant: 36).isActive = true
      directorNextBtn.heightAnchor.constraint(equalToConstant: 36).isActive = true
      directorNextBtn.accessibilityLabel = "下一步"
      directorNextBtn.addAction(UIAction { [weak self] _ in
        guard let self, self.exec(["action": "director_step", "delta": 1]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
      }, for: .touchUpInside)
      directorCloseBtn.setImage(UIImage(systemName: "xmark", withConfiguration: UIImage.SymbolConfiguration(pointSize: 12, weight: .medium)), for: .normal)
      directorCloseBtn.tintColor = ink2
      directorCloseBtn.backgroundColor = subtleBg
      directorCloseBtn.layer.cornerRadius = 18
      directorCloseBtn.layer.cornerCurve = .continuous
      directorCloseBtn.widthAnchor.constraint(equalToConstant: 36).isActive = true
      directorCloseBtn.heightAnchor.constraint(equalToConstant: 36).isActive = true
      directorCloseBtn.accessibilityLabel = "退出导演模式"
      directorCloseBtn.addAction(UIAction { [weak self] _ in
        guard let self, self.exec(["action": "director_set", "enabled": false]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
      }, for: .touchUpInside)
      var capCfg = UIButton.Configuration.plain()
      capCfg.title = "＋ 新镜"
      capCfg.baseForegroundColor = .white
      capCfg.background.backgroundColor = SFDesignTokens.primaryFill
      capCfg.background.cornerRadius = 18
      capCfg.contentInsets = NSDirectionalEdgeInsets(top: 0, leading: 12, bottom: 0, trailing: 12)
      capCfg.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
        var o = $0; o.font = .systemFont(ofSize: 12.5, weight: .semibold); return o
      }
      directorCaptureBtn.configuration = capCfg
      directorCaptureBtn.heightAnchor.constraint(equalToConstant: 36).isActive = true
      directorCaptureBtn.accessibilityIdentifier = "director.captureNext"
      directorCaptureBtn.addAction(UIAction { [weak self] _ in
        guard let self, self.exec(["action": "director_capture_next"]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
        self.setHint("已拍下新镜 · 新绘制图元自动入镜")
      }, for: .touchUpInside)

      var toggleCfg = UIButton.Configuration.plain()
      toggleCfg.title = "▶ 演播"
      toggleCfg.background.cornerRadius = 18
      toggleCfg.contentInsets = NSDirectionalEdgeInsets(top: 0, leading: 12, bottom: 0, trailing: 12)
      toggleCfg.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
        var o = $0; o.font = .systemFont(ofSize: 12.5, weight: .semibold); return o
      }
      directorModeToggleBtn.configuration = toggleCfg
      directorModeToggleBtn.heightAnchor.constraint(equalToConstant: 36).isActive = true
      directorModeToggleBtn.accessibilityIdentifier = "director.toggleMode"
      directorModeToggleBtn.addAction(UIAction { [weak self] _ in
        guard let self else { return }
        self.chooseTool("move")
        self.closeExpression()
        let next = self.directorMode == "present" ? "author" : "present"
        guard self.exec(["action": "director_set_mode", "mode": next]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
      }, for: .touchUpInside)

      for v in [directorPrevBtn, directorTextStack, directorDotsStack, directorNextBtn, directorCaptureBtn] {
        directorBar.addArrangedSubview(v)
      }
      view.addSubview(directorBar)


      restoreBeatPill.setTitle("↺ 复原本镜", for: .normal)
      restoreBeatPill.titleLabel?.font = .systemFont(ofSize: 12, weight: .semibold)
      restoreBeatPill.setTitleColor(.white, for: .normal)
      restoreBeatPill.backgroundColor = SFDesignTokens.primaryFill
      restoreBeatPill.layer.cornerRadius = 17
      restoreBeatPill.layer.cornerCurve = .continuous
      restoreBeatPill.layer.shadowColor = UIColor.black.cgColor
      restoreBeatPill.layer.shadowOpacity = 0.18
      restoreBeatPill.layer.shadowRadius = 8
      restoreBeatPill.layer.shadowOffset = CGSize(width: 0, height: 3)
      restoreBeatPill.isHidden = true
      restoreBeatPill.accessibilityIdentifier = "director.restoreBeat"
      restoreBeatPill.addAction(UIAction { [weak self] _ in
        guard let self, self.exec(["action": "director_restore_beat"]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
        self.setHint("已复原本镜参数与动点位置")
      }, for: .touchUpInside)
      view.addSubview(restoreBeatPill)


      // m11: Floating Liquid Glass Dual Viewport Card
      derivPanel.backgroundColor = .clear
      derivPanel.layer.cornerRadius = 22
      derivPanel.layer.cornerCurve = .continuous
      derivPanel.clipsToBounds = false
      derivPanel.isHidden = true

      derivSurface.layer.cornerRadius = 22
      derivSurface.layer.cornerCurve = .continuous
      derivSurface.clipsToBounds = true

      derivTopLine.isHidden = true
      derivGrabber.backgroundColor = ink3.withAlphaComponent(0.45)
      derivGrabber.layer.cornerRadius = 2
      derivGrabber.layer.cornerCurve = .continuous

      derivSurface.session = session
      derivSurface.onCursorChanged = { [weak self] wx in
        guard let self else { return }
        self.derivCursorX = wx
        self.updateLaser()
        self.updateDerivReadout()
      }
      derivPanel.addSubview(derivSurface)
      derivPanel.addSubview(derivTopLine)
      divider.addSubview(derivGrabber)

      // Unified dual viewport header matching BoardScan.swift
      derivHeader.axis = .horizontal
      derivHeader.alignment = .center
      derivHeader.distribution = .fill
      derivHeader.spacing = 6
      derivHeader.isLayoutMarginsRelativeArrangement = true
      derivHeader.layoutMargins = UIEdgeInsets(top: 0, left: 12, bottom: 0, right: 12)
      derivHeader.backgroundColor = .clear

      derivTitleLabel.font = .systemFont(ofSize: 13, weight: .semibold)
      derivTitleLabel.textColor = .label
      derivTitleLabel.lineBreakMode = .byTruncatingTail
      derivTitleLabel.setContentHuggingPriority(.defaultLow, for: .horizontal)
      derivTitleLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

      derivReadoutLabel.font = .monospacedDigitSystemFont(ofSize: 11.5, weight: .medium)
      derivReadoutLabel.textColor = ink2
      derivReadoutLabel.setContentHuggingPriority(.required, for: .horizontal)
      derivReadoutLabel.setContentCompressionResistancePriority(.required, for: .horizontal)

      chromeManager.styleHeaderPill(derivCurveBtn)
      derivCurveBtn.showsMenuAsPrimaryAction = true
      derivCurveBtn.configuration?.title = "f1′(x)"

      chromeManager.styleHeaderPill(derivOrderBtn)
      derivOrderBtn.configuration?.title = "f′"
      derivOrderBtn.accessibilityLabel = "切换一阶/二阶导数"
      derivOrderBtn.accessibilityIdentifier = "deriv.orderToggle"
      derivOrderBtn.addAction(UIAction { [weak self] _ in
        guard let self else { return }
        let next = self.derivOrder >= 2 ? 1 : 2
        guard self.exec(["action": "set_m11_options", "derivOrder": next]) != nil else { return }
        self.updateMenu()
      }, for: .touchUpInside)

      chromeManager.styleHeaderPill(derivCloseBtn, circular: true)
      derivCloseBtn.setImage(
        UIImage(systemName: "xmark", withConfiguration: UIImage.SymbolConfiguration(pointSize: 12, weight: .medium)),
        for: .normal)
      derivCloseBtn.accessibilityLabel = "关闭导数双视口"
      derivCloseBtn.addAction(UIAction { [weak self] _ in
        guard let self, self.exec(["action": "set_m11_options", "dualView": false]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
      }, for: .touchUpInside)

      derivHeader.addArrangedSubview(derivTitleLabel)
      derivHeader.addArrangedSubview(derivReadoutLabel)
      derivHeader.addArrangedSubview(derivCurveBtn)
      derivHeader.addArrangedSubview(derivOrderBtn)
      derivHeader.addArrangedSubview(derivCloseBtn)
      derivPanel.addSubview(derivHeader)
      view.addSubview(derivPanel)

      // 1. Top-Left Adaptive Liquid Glass Brand Pill
      makePill(topLeft, interactive: true)
      topLeft.spacing = 5
      topLeft.alignment = .center
      NotificationCenter.default.addObserver(
        self, selector: #selector(refreshBrandLogo), name: .smAppIconDidChange, object: nil)
      refreshBrandLogo()
      brandLogoBtn.titleLabel?.numberOfLines = 1
      brandLogoBtn.setTitle(" ▾", for: .normal)
      brandLogoBtn.titleLabel?.font = .systemFont(ofSize: 12, weight: .semibold)
      brandLogoBtn.contentEdgeInsets = UIEdgeInsets(top: 0, left: 8, bottom: 0, right: 10)
      brandLogoBtn.layer.cornerRadius = 18
      brandLogoBtn.layer.cornerCurve = .continuous
      brandLogoBtn.heightAnchor.constraint(equalToConstant: 36).isActive = true
      brandLogoBtn.accessibilityLabel = "主菜单"
      brandLogoBtn.addTarget(self, action: #selector(openBrandPanel), for: .touchUpInside)
      topLeft.addArrangedSubview(brandLogoBtn)


      // 2. Top-Right Adaptive Liquid Glass Actions Pill (Undo / Redo / = 算式 / ▶ 演播 / ▤)
      makePill(topRight, interactive: true)
      topRight.insetsLayoutMarginsFromSafeArea = false
      topRight.spacing = 5
      topRight.layer.cornerCurve = .circular
      topRight.clipsToBounds = true
      undoTopBtn.setImage(
        UIImage(systemName: "arrow.uturn.backward", withConfiguration: UIImage.SymbolConfiguration(pointSize: 14, weight: .medium)),
        for: .normal)
      undoTopBtn.accessibilityLabel = "撤销"
      undoTopBtn.layer.cornerRadius = 18
      undoTopBtn.layer.cornerCurve = .continuous
      undoTopBtn.widthAnchor.constraint(equalToConstant: 36).isActive = true
      undoTopBtn.heightAnchor.constraint(equalToConstant: 36).isActive = true
      undoTopBtn.addAction(UIAction { [weak self] _ in self?.undoEdit() }, for: .touchUpInside)

      redoTopBtn.setImage(
        UIImage(systemName: "arrow.uturn.forward", withConfiguration: UIImage.SymbolConfiguration(pointSize: 14, weight: .medium)),
        for: .normal)
      redoTopBtn.accessibilityLabel = "重做"
      redoTopBtn.layer.cornerRadius = 18
      redoTopBtn.layer.cornerCurve = .continuous
      redoTopBtn.widthAnchor.constraint(equalToConstant: 36).isActive = true
      redoTopBtn.heightAnchor.constraint(equalToConstant: 36).isActive = true
      redoTopBtn.addAction(UIAction { [weak self] _ in self?.redoEdit() }, for: .touchUpInside)

      focusTopBtn.setImage(
        UIImage(systemName: "arrow.up.left.and.arrow.down.right", withConfiguration: UIImage.SymbolConfiguration(pointSize: 14, weight: .medium)),
        for: .normal)
      focusTopBtn.accessibilityLabel = "专注模式"
      focusTopBtn.layer.cornerRadius = 18
      focusTopBtn.layer.cornerCurve = .continuous
      focusTopBtn.widthAnchor.constraint(equalToConstant: 36).isActive = true
      focusTopBtn.heightAnchor.constraint(equalToConstant: 36).isActive = true
      focusTopBtn.addAction(
        UIAction { [weak self] _ in
          guard let self else { return }
          self.focusMode.toggle()
          self.applyThemeColors()
        }, for: .touchUpInside)

      toggleDockBtn.setTitle(nil, for: .normal)
      toggleDockBtn.setImage(UIImage(systemName: "sidebar.right", withConfiguration: UIImage.SymbolConfiguration(pointSize: 14, weight: .medium)), for: .normal)
      toggleDockBtn.layer.cornerRadius = 18
      toggleDockBtn.layer.cornerCurve = .circular
      toggleDockBtn.clipsToBounds = true
      toggleDockBtn.adjustsImageWhenHighlighted = false
      toggleDockBtn.widthAnchor.constraint(equalToConstant: 36).isActive = true
      toggleDockBtn.heightAnchor.constraint(equalToConstant: 36).isActive = true
      toggleDockBtn.accessibilityLabel = "显示或隐藏侧栏"
      toggleDockBtn.addAction(
        UIAction { [weak self] _ in
          guard let self else { return }
          self.toggleDrawer()
          self.view.endEditing(true)
          self.view.setNeedsLayout()
        }, for: .touchUpInside)

      settingsTopBtn.setTitle(nil, for: .normal)
      settingsTopBtn.setImage(UIImage(systemName: "gearshape", withConfiguration: UIImage.SymbolConfiguration(pointSize: 14, weight: .medium)), for: .normal)
      settingsTopBtn.tintColor = ink2
      settingsTopBtn.layer.cornerRadius = 18
      settingsTopBtn.layer.cornerCurve = .continuous
      settingsTopBtn.widthAnchor.constraint(equalToConstant: 36).isActive = true
      settingsTopBtn.heightAnchor.constraint(equalToConstant: 36).isActive = true
      settingsTopBtn.accessibilityLabel = "应用设置"
      settingsTopBtn.accessibilityIdentifier = "topbar.settings"
      settingsTopBtn.addAction(
        UIAction { [weak self] _ in self?.presentAppSettings() }, for: .touchUpInside)

      topRight.addArrangedSubview(undoTopBtn)
      topRight.addArrangedSubview(redoTopBtn)
      topRight.addArrangedSubview(hudSep())
      topRight.addArrangedSubview(formulaButton)
      topRight.addArrangedSubview(directorModeToggleBtn)
      topRight.addArrangedSubview(toggleDockBtn)
      topRight.alignment = .center

      // 2b. Floating Focus Mode Exit Pill
      focusExitPill.setImage(
        UIImage(systemName: "arrow.down.right.and.arrow.up.left", withConfiguration: UIImage.SymbolConfiguration(pointSize: 14, weight: .medium)),
        for: .normal)
      focusExitPill.setTitle(" 退出专注", for: .normal)
      focusExitPill.titleLabel?.font = .systemFont(ofSize: 13, weight: .semibold)
      focusExitPill.accessibilityLabel = "退出专注模式"
      focusExitPill.layer.cornerRadius = 22
      focusExitPill.layer.cornerCurve = .continuous
      attachGlassBackdrop(to: focusExitPill, cornerRadius: 22, interactive: true)
      updateGlassBackdrop(for: focusExitPill)
      focusExitPill.isHidden = true
      focusExitPill.addAction(UIAction { [weak self] _ in self?.exitFocusMode() }, for: .touchUpInside)
      view.addSubview(focusExitPill)

      selectionMath.installClose()
      selectionMath.accessibilityIdentifier = "selection.math"
      selectionStyle.accessibilityIdentifier = "selection.style"
      for bar in [selectionMath, selectionStyle] as [SMSelectionBar] {
        bar.delegate = self
        attachGlassBackdrop(to: bar, cornerRadius: 22, interactive: false)
      }

      // 4. Bottom-Center Dark Tool Status Bar
      statusBar.backgroundColor = statusDark
      statusBar.layer.cornerRadius = 8
      statusBar.spacing = 7
      statusBar.alignment = .center
      statusBar.isLayoutMarginsRelativeArrangement = true
      statusBar.layoutMargins = UIEdgeInsets(top: 4, left: 10, bottom: 4, right: 10)
      statusBar.layer.shadowColor = ink.cgColor
      statusBar.layer.shadowOpacity = 0.18
      statusBar.layer.shadowRadius = 8
      statusBar.layer.shadowOffset = CGSize(width: 0, height: 2)
      view.addSubview(statusBar)

      var pauseCfg = UIButton.Configuration.filled()
      pauseCfg.title = "暂停动画"
      pauseCfg.baseBackgroundColor = UIColor(red: 0.85, green: 0.47, blue: 0.02, alpha: 1)
      pauseCfg.baseForegroundColor = .white
      pauseCfg.cornerStyle = .fixed
      pauseCfg.background.cornerRadius = 5
      pauseCfg.contentInsets = NSDirectionalEdgeInsets(top: 3, leading: 8, bottom: 3, trailing: 8)
      pauseCfg.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { val in
        var copy = val
        copy.font = .systemFont(ofSize: 11.5, weight: .semibold)
        return copy
      }
      pauseStatusBtn.configuration = pauseCfg
      pauseStatusBtn.isHidden = true
      pauseStatusBtn.addAction(UIAction { [weak self] _ in self?.pause() }, for: .touchUpInside)

      unitLabel.font = .systemFont(ofSize: 11.5, weight: .medium)
      unitLabel.textColor = UIColor(white: 0.92, alpha: 1)
      amountField.textColor = .white
      amountField.backgroundColor = UIColor(white: 1, alpha: 0.14)
      amountField.layer.cornerRadius = 6
      amountField.layer.cornerCurve = .continuous
      amountField.layer.borderWidth = hairlineWidth
      amountField.layer.borderColor = UIColor(white: 1, alpha: 0.25).cgColor
      amountField.font = .monospacedDigitSystemFont(ofSize: 12, weight: .regular)
      amountField.textAlignment = .center
      amountField.keyboardType = .numbersAndPunctuation
      amountField.accessibilityLabel = "工具数值"
      amountField.widthAnchor.constraint(equalToConstant: 56).isActive = true
      amountField.heightAnchor.constraint(equalToConstant: 24).isActive = true
      settingWrap.spacing = 4
      settingWrap.alignment = .center
      settingWrap.addArrangedSubview(unitLabel)
      settingWrap.addArrangedSubview(amountField)
      settingWrap.isHidden = true

      noteField.placeholder = "输入标注文字，点画布放置"
      noteField.textColor = .white
      noteField.attributedPlaceholder = NSAttributedString(
        string: "输入标注文字，点画布放置",
        attributes: [.foregroundColor: UIColor(white: 0.72, alpha: 1)])
      noteField.backgroundColor = UIColor(white: 1, alpha: 0.14)
      noteField.layer.cornerRadius = 6
      noteField.layer.cornerCurve = .continuous
      noteField.layer.borderWidth = hairlineWidth
      noteField.layer.borderColor = UIColor(white: 1, alpha: 0.25).cgColor
      noteField.font = .systemFont(ofSize: 12)
      noteField.accessibilityLabel = "标注文字"
      noteField.widthAnchor.constraint(equalToConstant: 162).isActive = true
      noteField.heightAnchor.constraint(equalToConstant: 24).isActive = true
      noteField.leftView = UIView(frame: CGRect(x: 0, y: 0, width: 6, height: 1))
      noteField.leftViewMode = .always
      noteField.returnKeyType = .done
      noteField.delegate = self
      noteField.isHidden = true

      progressLabel.font = .systemFont(ofSize: 11.5, weight: .semibold)
      progressLabel.textColor = UIColor(red: 0.58, green: 0.77, blue: 0.99, alpha: 1)
      progressLabel.isHidden = true

      hint.font = .systemFont(ofSize: 12)
      hint.textColor = UIColor(red: 0.89, green: 0.91, blue: 0.94, alpha: 1)
      hint.lineBreakMode = .byTruncatingTail
      hint.text = "点  ·  点选画布，靠近图形可吸附"
      hint.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

      func styleStatusBtn(_ b: UIButton, _ title: String, primary: Bool = false) {
        var cfg = UIButton.Configuration.filled()
        cfg.title = title
        cfg.baseForegroundColor = .white
        cfg.baseBackgroundColor = primary ? accent : UIColor(white: 1, alpha: 0.16)
        cfg.cornerStyle = .fixed
        cfg.background.cornerRadius = 5
        cfg.contentInsets = NSDirectionalEdgeInsets(top: 3, leading: 8, bottom: 3, trailing: 8)
        cfg.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { val in
          var copy = val
          copy.font = .systemFont(ofSize: 11.5, weight: .medium)
          return copy
        }
        b.configuration = cfg
      }
      styleStatusBtn(stepBackBtn, "上一步")
      stepBackBtn.isHidden = true
      stepBackBtn.addAction(UIAction { [weak self] _ in self?.stepBackPick() }, for: .touchUpInside)

      styleStatusBtn(doneBtn, "完成", primary: true)
      doneBtn.isHidden = true
      doneBtn.addAction(UIAction { [weak self] _ in self?.finishMultiTool() }, for: .touchUpInside)

      styleStatusBtn(cancelBtn, "取消")
      cancelBtn.isHidden = true
      cancelBtn.addAction(UIAction { [weak self] _ in
        guard let self else { return }
        if self.attachingNode != nil {
          self.attachingNode = nil
          self.resetDraft()
        } else {
          self.chooseTool("move")
        }
      }, for: .touchUpInside)

      for v in [pauseStatusBtn, settingWrap, noteField, progressLabel, hint, stepBackBtn, doneBtn, cancelBtn] as [UIView] {
        statusBar.addArrangedSubview(v)
      }


      // Right drawer
      dock.axis = .vertical
      dock.backgroundColor = .clear
      dock.isOpaque = false
      dock.layer.borderColor = hairline.cgColor
      dock.layer.borderWidth = hairlineWidth
      view.addSubview(dock)

      tabContainer.isOpaque = false
      tabContainer.backgroundColor = .clear
      tabContainerHeight = tabContainer.heightAnchor.constraint(equalToConstant: 52)
      tabContainerHeight.isActive = true
      pages.translatesAutoresizingMaskIntoConstraints = false
      pages.backgroundColor = isDarkTheme ? UIColor.white.withAlphaComponent(0.08) : UIColor.black.withAlphaComponent(0.05)
      pages.layer.cornerRadius = 18
      pages.layer.cornerCurve = .continuous
      pages.isLayoutMarginsRelativeArrangement = true
      pages.layoutMargins = UIEdgeInsets(top: 3, left: 3, bottom: 3, right: 3)
      pages.distribution = .fillEqually
      tabContainer.addSubview(pages)
      pagesTopConstraint = pages.topAnchor.constraint(equalTo: tabContainer.topAnchor, constant: 10)
      NSLayoutConstraint.activate([
        pages.leadingAnchor.constraint(equalTo: tabContainer.leadingAnchor, constant: 12),
        pages.trailingAnchor.constraint(equalTo: tabContainer.trailingAnchor, constant: -12),
        pagesTopConstraint,
        pages.heightAnchor.constraint(equalToConstant: 36),
        pages.bottomAnchor.constraint(equalTo: tabContainer.bottomAnchor, constant: -6),
      ])
      let makeTab: (String, Int) -> UIButton = { [weak self] title, idx in
        var cfg = UIButton.Configuration.plain()
        cfg.title = title
        cfg.contentInsets = NSDirectionalEdgeInsets(top: 0, leading: 12, bottom: 0, trailing: 12)
        cfg.background.cornerRadius = 15
        let b = SFDesignTokens.button(configuration: cfg, primaryAction: UIAction { _ in
          self?.selectTab(idx)
        })
        b.accessibilityLabel = title
        b.layer.cornerRadius = 15
        b.layer.cornerCurve = .continuous
        return b
      }
      let algTab = makeTab("代数", 0)
      let toolTab = makeTab("工具", 1)

      pages.addArrangedSubview(algTab)
      pages.addArrangedSubview(toolTab)

      tabUnderline.isHidden = true
      dock.addArrangedSubview(tabContainer)
      dock.addArrangedSubview(hairlineView())

      // Setup Layers Tab (m10 & m11 visible right inside the inspector!)
      layersScroll.isOpaque = false
      layersScroll.backgroundColor = .clear
      layersScroll.isHidden = true
      layersStack.axis = .vertical
      layersStack.spacing = 6
      layersStack.translatesAutoresizingMaskIntoConstraints = false
      layersScroll.addSubview(layersStack)
      NSLayoutConstraint.activate([
        layersStack.leadingAnchor.constraint(equalTo: layersScroll.contentLayoutGuide.leadingAnchor, constant: 14),
        layersStack.trailingAnchor.constraint(equalTo: layersScroll.contentLayoutGuide.trailingAnchor, constant: -14),
        layersStack.topAnchor.constraint(equalTo: layersScroll.contentLayoutGuide.topAnchor, constant: 10),
        layersStack.bottomAnchor.constraint(equalTo: layersScroll.contentLayoutGuide.bottomAnchor, constant: -16),
        layersStack.widthAnchor.constraint(equalTo: layersScroll.frameLayoutGuide.widthAnchor, constant: -28),
      ])
      dock.addArrangedSubview(layersScroll)

      // 7. Algebra Tab
      algebra.axis = .vertical
      dock.addArrangedSubview(algebra)
      configureParameters()
      setupMotion()
      algebra.addArrangedSubview(parameterBar)
      algebra.addArrangedSubview(motion)

      objects.sectionFooterHeight = .leastNormalMagnitude
      objects.estimatedSectionFooterHeight = 0
      objects.sectionHeaderTopPadding = 0
      objects.dataSource = self
      objects.delegate = self
      objects.separatorInset = UIEdgeInsets(top: 0, left: 40, bottom: 0, right: 16)
      objects.separatorColor = hairline
      objects.backgroundColor = .clear
      objects.isOpaque = false
      objects.keyboardDismissMode = .interactive
      objects.register(AlgebraRowCell.self, forCellReuseIdentifier: AlgebraRowCell.reuseID)
      algebra.addArrangedSubview(objects)

      // Inline Sampi search-radius composer pill (no outer card border!)
      entryRow.spacing = 6
      entryRow.alignment = .center
      entryRow.backgroundColor = isDarkTheme ? UIColor.white.withAlphaComponent(0.08) : UIColor(red: 0.937, green: 0.945, blue: 0.953, alpha: 1)
      entryRow.layer.cornerRadius = 11
      entryRow.layer.cornerCurve = .continuous
      entryRow.layer.borderWidth = 0
      entryRow.isLayoutMarginsRelativeArrangement = true
      entryRow.layoutMargins = UIEdgeInsets(top: 0, left: 4, bottom: 0, right: 4)
      selector.setTitle("＋", for: .normal)
      selector.setTitleColor(ink2, for: .normal)
      selector.titleLabel?.font = .systemFont(ofSize: 17, weight: .regular)
      selector.showsMenuAsPrimaryAction = true
      selector.accessibilityIdentifier = "curves"
      selector.accessibilityLabel = "函数菜单"
      selector.widthAnchor.constraint(equalToConstant: 36).isActive = true
      selector.heightAnchor.constraint(equalToConstant: 40).isActive = true
      // Hide redundant entrySep inside borderless composer
      let entrySep = UIView()
      entrySep.isHidden = true
      entrySep.widthAnchor.constraint(equalToConstant: 0).isActive = true
      input.borderStyle = .none
      input.font = .systemFont(ofSize: 14)
      input.placeholder = "输入公式或指令…"
      input.autocorrectionType = .no
      input.autocapitalizationType = .none
      input.smartQuotesType = .no
      input.smartDashesType = .no
      input.clearButtonMode = .whileEditing
      input.returnKeyType = .done
      input.delegate = self
      input.inputView = UIView(frame: CGRect(x: 0, y: 0, width: 1, height: 1))
      input.inputAssistantItem.leadingBarButtonGroups = []
      input.inputAssistantItem.trailingBarButtonGroups = []
      input.accessibilityIdentifier = "formula"
      input.addTarget(self, action: #selector(clearSelectionIfEmpty), for: .editingChanged)
      let doneKey = control("", nil, 30) { $0.submit() }
      doneKey.setImage(UIImage(systemName: "arrow.up", withConfiguration: UIImage.SymbolConfiguration(pointSize: 13, weight: .bold)), for: .normal)
      doneKey.tintColor = .white
      doneKey.backgroundColor = SFDesignTokens.primaryFill
      doneKey.layer.cornerRadius = 8
      doneKey.layer.cornerCurve = .continuous
      doneKey.widthAnchor.constraint(equalToConstant: 28).isActive = true
      doneKey.heightAnchor.constraint(equalToConstant: 28).isActive = true
      doneKey.accessibilityLabel = "确认"
      entryRow.addArrangedSubview(selector)
      entryRow.addArrangedSubview(entrySep)
      entryRow.addArrangedSubview(input)
      entryRow.addArrangedSubview(doneKey)
      entryWrap.frame = CGRect(x: 0, y: 0, width: panelWidth, height: 94)
      entryWrap.isOpaque = false
      entryWrap.backgroundColor = .clear
      entryRow.translatesAutoresizingMaskIntoConstraints = false
      entryWrap.addSubview(entryRow)
      NSLayoutConstraint.activate([
        entryRow.leadingAnchor.constraint(equalTo: entryWrap.leadingAnchor, constant: 10),
        entryRow.trailingAnchor.constraint(equalTo: entryWrap.trailingAnchor, constant: -10),
        entryRow.topAnchor.constraint(equalTo: entryWrap.topAnchor, constant: 43),
        entryRow.bottomAnchor.constraint(equalTo: entryWrap.bottomAnchor, constant: -7),
      ])
      objects.tableFooterView = entryWrap

      // Command autocomplete bar powered by Rust `command_catalog_json()`
      cmdSuggestScroll.showsHorizontalScrollIndicator = false
      cmdSuggestScroll.isHidden = true
      cmdSuggestScroll.isOpaque = false
      cmdSuggestScroll.backgroundColor = .clear
      cmdSuggestScroll.heightAnchor.constraint(equalToConstant: 36).isActive = true
      cmdSuggestStack.axis = .horizontal
      cmdSuggestStack.spacing = 6
      cmdSuggestStack.alignment = .center
      cmdSuggestStack.translatesAutoresizingMaskIntoConstraints = false
      cmdSuggestScroll.addSubview(cmdSuggestStack)
      NSLayoutConstraint.activate([
        cmdSuggestStack.leadingAnchor.constraint(equalTo: cmdSuggestScroll.contentLayoutGuide.leadingAnchor, constant: 10),
        cmdSuggestStack.trailingAnchor.constraint(equalTo: cmdSuggestScroll.contentLayoutGuide.trailingAnchor, constant: -10),
        cmdSuggestStack.topAnchor.constraint(equalTo: cmdSuggestScroll.contentLayoutGuide.topAnchor, constant: 3),
        cmdSuggestStack.bottomAnchor.constraint(equalTo: cmdSuggestScroll.contentLayoutGuide.bottomAnchor, constant: -3),
        cmdSuggestStack.heightAnchor.constraint(equalToConstant: 30),
      ])
      cmdSuggestScroll.translatesAutoresizingMaskIntoConstraints = false
      entryWrap.addSubview(cmdSuggestScroll)
      NSLayoutConstraint.activate([
        cmdSuggestScroll.leadingAnchor.constraint(equalTo: entryWrap.leadingAnchor),
        cmdSuggestScroll.trailingAnchor.constraint(equalTo: entryWrap.trailingAnchor),
        cmdSuggestScroll.topAnchor.constraint(equalTo: entryWrap.topAnchor, constant: 4)
      ])
      loadCommandCatalog()
      updateCommandSuggestions()

      // Function value table panel
      buildValueTablePanel()
      algebra.addArrangedSubview(vtPanel)

      // Probe bar (keeps f1(x) = ... readout accessible)
      propertiesBtn.setTitle("属性与微积分", for: .normal)
      propertiesBtn.setImage(
        UIImage(systemName: "slider.horizontal.3", withConfiguration: UIImage.SymbolConfiguration(pointSize: 12)),
        for: .normal)
      propertiesBtn.setTitleColor(ink2, for: .normal)
      propertiesBtn.tintColor = ink2
      propertiesBtn.titleLabel?.font = .systemFont(ofSize: 11.5, weight: .medium)
      propertiesBtn.showsMenuAsPrimaryAction = true
      probeBar.spacing = 6
      probeBar.alignment = .center
      probeBar.backgroundColor = subtleBg
      probeBar.isLayoutMarginsRelativeArrangement = true
      probeBar.layoutMargins = UIEdgeInsets(top: 4, left: 10, bottom: 4, right: 8)
      probeBar.heightAnchor.constraint(equalToConstant: 36).isActive = true
      probeBar.addArrangedSubview(probe)
      probeBar.addArrangedSubview(readout)
      probeBar.addArrangedSubview(propertiesBtn)
      algebra.addArrangedSubview(hairlineView())
      algebra.addArrangedSubview(probeBar)

      // 8. Tools Tab & 4-Tab Keypad
      buildPalette()
      buildKeys()

      // 9. Resizer splitter
      let panResize = UIPanGestureRecognizer(target: self, action: #selector(resizeDock))
      let dblReset = UITapGestureRecognizer(target: self, action: #selector(resetDockWidth))
      dblReset.numberOfTapsRequired = 2
      dockHandle.addGestureRecognizer(panResize)
      dockHandle.addGestureRecognizer(dblReset)
      view.addSubview(dockHandle)

      installStage()
      showPage(false)
      refreshDisplay()
    }

    private func confirmClear() {
      let alert = UIAlertController(title:"清空画板和分镜？",message:"此操作同时移除算式和分镜，之后可撤销。",preferredStyle:.alert)
      alert.addAction(UIAlertAction(title:"取消",style:.cancel))
      alert.addAction(UIAlertAction(title:"新建空白画板",style:.destructive) { [weak self] _ in
        guard let self else { return }
        self.pause()
        self.scan.close()
        if self.exec(["action": "clear"]) != nil {
          self.selectedKey = nil
          self.picks.removeAll()
          self.updateMenu()
          self.plot.refresh()
          self.setHint("画板已清空")
        }
      })
      present(alert, animated: true)
    }

    private func loadDemo(_ demo: MathDemoTemplate) {
      pause()
      let doc: [String: Any] = [
        "format": "sfgraph",
        "version": 1,
        "mode": "graphing",
        "axes": true,
        "smParallel": 1,
        "box": demo.box,
        "params": ["a": 1, "b": 1, "c": 0, "d": 1, "k": 1, "m": 1, "n": 1, "r": 1],
        "curves": demo.curves,
        "nodes": demo.nodes,
      ]
      guard let data = try? JSONSerialization.data(withJSONObject: doc), replaceDocument(data) else {
        setHint("示例加载失败")
        return
      }
      onFileReplacement?()
      setHint("已载入示例：\(demo.title)")
    }

    private func buildValueTablePanel() {
      vtPanel.axis = .vertical
      vtPanel.spacing = 4
      vtPanel.backgroundColor = subtleBg
      vtPanel.isLayoutMarginsRelativeArrangement = true
      vtPanel.layoutMargins = UIEdgeInsets(top: 6, left: 8, bottom: 6, right: 8)
      vtPanel.isHidden = true
      let head = UIStackView()
      vtTitle.font = .systemFont(ofSize: 12, weight: .semibold)
      vtTitle.textColor = ink
      let close = sfControl("", "xmark", 26) { owner in
        owner.vtCurveIndex = nil
        owner.vtPanel.isHidden = true
        _ = owner.exec(["action": "clear_table_overlay"])
        owner.plot.refresh()
      }
      close.accessibilityLabel = "关闭数值表"
      head.addArrangedSubview(vtTitle)
      head.addArrangedSubview(close)
      vtPanel.addArrangedSubview(head)

      let controls = UIStackView()
      controls.spacing = 4
      for (label, field, def) in [("从", vtStart, "-2"), ("到", vtEnd, "2"), ("步长", vtStep, "1")] {
        let lbl = UILabel()
        lbl.text = label
        lbl.font = .systemFont(ofSize: 11)
        lbl.textColor = ink3
        field.text = def
        field.borderStyle = .roundedRect
        field.font = .monospacedDigitSystemFont(ofSize: 11.5, weight: .regular)
        field.keyboardType = .numbersAndPunctuation
        field.addTarget(self, action: #selector(refreshValueTable), for: .editingChanged)
        controls.addArrangedSubview(lbl)
        controls.addArrangedSubview(field)
      }
      vtPanel.addArrangedSubview(controls)

      vtTable.dataSource = self
      vtTable.rowHeight = 26
      vtTable.layer.cornerRadius = 8
      vtTable.layer.cornerCurve = .continuous
      vtTable.layer.borderWidth = hairlineWidth
      vtTable.layer.borderColor = hairline.cgColor
      vtTable.heightAnchor.constraint(equalToConstant: 120).isActive = true
      vtPanel.addArrangedSubview(vtTable)
    }

    private func openValueTable(curveIndex: Int, colorHex: String) {
      vtCurveIndex = curveIndex
      vtColorHex = colorHex
      vtPanel.isHidden = false
      refreshValueTable()
    }

    @objc private func refreshValueTable() {
      guard let ci = vtCurveIndex,
        let start = Double(vtStart.text ?? ""), let end = Double(vtEnd.text ?? ""),
        let step = Double(vtStep.text ?? ""), step > 0, end >= start
      else { return }
      if let res = exec(["action": "value_table", "curve": ci, "start": start, "end": end, "step": step, "color": vtColorHex]),
        let rows = res["rows"] as? [[Any]]
      {
        let name = curvesState.indices.contains(ci) ? (curvesState[ci]["name"] as? String ?? "f") : "f"
        vtTitle.text = "\(name)(x) 函数值表"
        vtRows = rows
        vtTable.reloadData()
        plot.refresh()
      }
    }

    private func buildPalette() {
      palette.axis = .vertical
      dock.addArrangedSubview(palette)
      filter.borderStyle = .roundedRect
      filter.placeholder = "搜索工具，如 垂线、圆、面积…"
      filter.font = .systemFont(ofSize: 13)
      filter.backgroundColor = subtleBg
      filter.clearButtonMode = .whileEditing
      filter.addTarget(self, action: #selector(refreshTools), for: .editingChanged)
      let search = UIStackView(arrangedSubviews: [filter])
      search.isLayoutMarginsRelativeArrangement = true
      search.layoutMargins = UIEdgeInsets(top: 8, left: 10, bottom: 7, right: 10)
      palette.addArrangedSubview(search)
      palette.addArrangedSubview(hairlineView())
      let scroll = UIScrollView()
      scroll.keyboardDismissMode = .onDrag
      palette.addArrangedSubview(scroll)
      groups.axis = .vertical
      groups.spacing = 6
      groups.isLayoutMarginsRelativeArrangement = true
      groups.layoutMargins = UIEdgeInsets(top: 8, left: 9, bottom: 14, right: 9)
      groups.translatesAutoresizingMaskIntoConstraints = false
      scroll.addSubview(groups)
      let content = scroll.contentLayoutGuide
      NSLayoutConstraint.activate([
        groups.leadingAnchor.constraint(equalTo: content.leadingAnchor),
        groups.topAnchor.constraint(equalTo: content.topAnchor),
        groups.trailingAnchor.constraint(equalTo: content.trailingAnchor),
        groups.bottomAnchor.constraint(equalTo: content.bottomAnchor),
        groups.widthAnchor.constraint(equalTo: scroll.frameLayoutGuide.widthAnchor),
      ])
      refreshTools()
    }

    @objc private func refreshTools() {
      groups.arrangedSubviews.forEach { $0.removeFromSuperview() }
      let query = (filter.text ?? "").trimmingCharacters(in: .whitespaces).lowercased()
      var seen = Set<String>()
      let activeGroups = (query.isEmpty && !showExtraTools)
        ? MathCatalog.groups.filter { !$0.extra }
        : MathCatalog.groups
      for group in activeGroups {
        let matched = group.ids.compactMap { MathCatalog.toolByID[$0] }.filter { def in
          if query.isEmpty { return true }
          if seen.contains(def.id) { return false }
          let hit = (group.name + def.title + def.help + def.id).lowercased().contains(query)
          if hit { seen.insert(def.id) }
          return hit
        }
        if matched.isEmpty { continue }
        let label = UILabel()
        label.text = group.name
        label.textColor = ink2
        label.font = .systemFont(ofSize: 11, weight: .semibold)
        groups.addArrangedSubview(label)
        for start in stride(from: 0, to: matched.count, by: 4) {
          let row = UIStackView()
          row.distribution = .fillEqually
          row.spacing = 2
          row.heightAnchor.constraint(equalToConstant: 48).isActive = true
          for j in start..<(start + 4) {
            guard j < matched.count else {
              row.addArrangedSubview(UIView())
              continue
            }
            let tool = matched[j]
            var c = UIButton.Configuration.plain()
            c.title = tool.title
            c.image = MathSVGIcon.image(path: tool.svgPath, size: 17, lineWidth: 1.65)
            c.imagePlacement = .top
            c.imagePadding = 3.5
            c.contentInsets = NSDirectionalEdgeInsets(top: 4, leading: 1, bottom: 3, trailing: 1)
            c.baseForegroundColor = tool.id == selectedTool ? accent : ink2
            c.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { val in
              var copy = val
              copy.font = .systemFont(ofSize: 10.5, weight: tool.id == self.selectedTool ? .semibold : .regular)
              return copy
            }
            let b = SFDesignTokens.button(
              configuration: c,
              primaryAction: UIAction { [weak self] _ in
                guard let self else { return }
                self.filter.resignFirstResponder()
                self.chooseTool(tool.id)
                if self.narrow == true {
                  self.collapsed = true
                  self.view.setNeedsLayout()
                }
              })
            b.accessibilityLabel = tool.title
            b.layer.cornerRadius = 10
            b.layer.cornerCurve = .continuous
            // Borderless tool tiles — zero outlines, soft tint only on active!
            if tool.id == selectedTool {
              b.backgroundColor = accentSoft
              b.accessibilityTraits.insert(.selected)
            }
            row.addArrangedSubview(b)
          }
          groups.addArrangedSubview(row)
        }
      }
      if query.isEmpty {
        let more = control(showExtraTools ? "收起更多工具 ▴" : "更多 ▾") { owner in
          owner.showExtraTools.toggle()
          owner.refreshTools()
        }
        more.setTitleColor(accent, for: .normal)
        more.accessibilityLabel = showExtraTools ? "收起更多工具" : "更多工具"
        more.heightAnchor.constraint(equalToConstant: 36).isActive = true
        groups.addArrangedSubview(more)
      } else if groups.arrangedSubviews.isEmpty {
        let empty = UILabel()
        empty.text = "没有匹配的工具"
        empty.textAlignment = .center
        empty.font = .systemFont(ofSize: 12.5)
        empty.textColor = ink3
        groups.addArrangedSubview(empty)
      }
    }

    private func buildKeys() {
      dock.addArrangedSubview(hairlineView())
      mathKeypad.onKey = { [weak self] item in self?.pressKey(item) }
      mathKeypad.onToggleFold = { [weak self] in
        guard let self else { return }
        self.folded = !self.keys.isHidden
        self.view.setNeedsLayout()
      }
      dock.addArrangedSubview(mathKeypad)
    }

    private func pressKey(_ item: MathKeypadItem) {
      if toolPage {
        showPage(false)
        dock.layoutIfNeeded()
      }
      if let footer = objects.tableFooterView {
        objects.scrollRectToVisible(footer.frame, animated: false)
      }
      input.becomeFirstResponder()
      switch item.token {
      case "ENTER":
        submit()
      case "BKSP":
        input.deleteBackward()
      case "LEFT", "RIGHT":
        if let caret = input.selectedTextRange?.start,
          let next = input.position(from: caret, offset: item.token == "LEFT" ? -1 : 1)
        {
          input.selectedTextRange = input.textRange(from: next, to: next)
        }
      default:
        // Keep testCompact compatible: pressing x² on empty input writes "x^2"
        let text = (item.label == "x²" && (input.text ?? "").isEmpty) ? "x^2" : item.token
        input.insertText(text)
        if let parenIdx = text.firstIndex(of: "("), text != "f(x)=", text != "g(x)=" {
          let back = text.distance(from: parenIdx, to: text.endIndex) - 1
          if back > 0, let caret = input.selectedTextRange?.start,
            let target = input.position(from: caret, offset: -back)
          {
            input.selectedTextRange = input.textRange(from: target, to: target)
          }
        }
      }
    }

    // MARK: - Layout
    override func viewDidLayoutSubviews() {
      super.viewDidLayoutSubviews()
      // Edge-to-edge layout eliminates the blank safe-area strip at bottom and top!
      let bounds = view.bounds
      guard bounds.width > 0, bounds.height > 0 else { return }
      let safe = view.safeAreaInsets
      let topPad: CGFloat = safe.top > 0 ? max(18, safe.top + 14) : 14
      let bottomPad: CGFloat = 12
      let tabTop: CGFloat = 10
      if pagesTopConstraint.constant != tabTop || tabContainerHeight.constant != tabTop + 42 {
        pagesTopConstraint.constant = tabTop
        tabContainerHeight.constant = tabTop + 42
      }
      let keyBottomPad: CGFloat = max(10, safe.bottom * 0.5)
      if abs(keys.layoutMargins.bottom - keyBottomPad) > 0.5 {
        keys.layoutMargins = UIEdgeInsets(top: 4, left: 8, bottom: keyBottomPad, right: 8)
      }
      let compact = bounds.width <= 620
      if narrow != compact {
        narrow = compact
        if compact { collapsed = true }
      }
      layoutStage(bounds, top: topPad, bottom: max(bottomPad,safe.bottom))
    }

    private func shouldShowStatusBar() -> Bool {
      !pauseStatusBtn.isHidden || !settingWrap.isHidden || !noteField.isHidden
        || !progressLabel.isHidden || !stepBackBtn.isHidden || !doneBtn.isHidden
        || !cancelBtn.isHidden || attachingNode != nil || clock != nil
    }

    private func syncStatusBar() {
      let active = !picks.isEmpty
      let hasNum = MathCatalog.numericSpecs[selectedTool] != nil
      let isMulti = MathCatalog.multiIDs.contains(selectedTool)
      if let state = selectionState, state.attaching != (attachingNode != nil) || state.playing != (clock != nil) {
        syncSelectionBars()
      }
      pauseStatusBtn.isHidden = clock == nil
      settingWrap.isHidden = !hasNum
      if let spec = MathCatalog.numericSpecs[selectedTool] {
        unitLabel.text = spec.0
      }
      noteField.isHidden = selectedTool != "noteText"
      stepBackBtn.isHidden = !active
      doneBtn.isHidden = !isMulti
      doneBtn.isEnabled = picks.count >= (selectedTool == "many" ? 3 : 2)
      doneBtn.alpha = doneBtn.isEnabled ? 1.0 : 0.45
      cancelBtn.isHidden = !(active || isMulti || hasNum || attachingNode != nil)
      if active, let def = MathCatalog.toolByID[selectedTool] {
        progressLabel.isHidden = false
        let suffix = isMulti ? " 点" : " / \(def.pattern.count)"
        progressLabel.text = "\(def.title) \(picks.count)\(suffix)"
      } else {
        progressLabel.isHidden = true
      }
      view.setNeedsLayout()
    }

    private func setHint(_ msg: String) {
      hint.text = msg
      syncStatusBar()
    }

    private func showPage(_ tools: Bool) {
      selectTab(tools ? 1 : 0)
    }

    private func selectTab(_ index: Int) {
      activeTab = index
      view.endEditing(true)
      algebra.isHidden = (index != 0)
      palette.isHidden = (index != 1)
      layersScroll.isHidden = (index != 2)
      if index == 2 { rebuildLayersTab() }
      for i in 0..<pages.arrangedSubviews.count {
        guard let btn = pages.arrangedSubviews[i] as? UIButton else { continue }
        let on = (i == (index == 2 ? 0 : index))
        var cfg = btn.configuration ?? UIButton.Configuration.plain()
        cfg.baseForegroundColor = on ? (isDarkTheme ? ink : SFDesignTokens.ink) : ink2
        cfg.background.backgroundColor = on ? (isDarkTheme ? cardBg : .white) : .clear
        cfg.background.cornerRadius = 15
        cfg.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { incoming in
          var out = incoming
          out.font = .systemFont(ofSize: 12.5, weight: on ? .semibold : .medium)
          return out
        }
        btn.configuration = cfg
        btn.backgroundColor = .clear
        btn.layer.shadowColor = SFDesignTokens.shadowColor.cgColor
        btn.layer.shadowOpacity = on ? (isDarkTheme ? 0.25 : 0.08) : 0
        btn.layer.shadowRadius = 4
        btn.layer.shadowOffset = CGSize(width: 0, height: 1)
      }
      view.setNeedsLayout()
    }

    private func rebuildLayersTab() {
      layersStack.arrangedSubviews.forEach { $0.removeFromSuperview() }
      func sectionLabel(_ text: String) -> UILabel {
        let l = UILabel()
        l.text = text
        l.font = .systemFont(ofSize: 11, weight: .semibold)
        l.textColor = ink2
        return l
      }
      func flatRow(title: String, subtitle: String, checked: Bool, action: @escaping () -> Void) -> UIButton {
        let b = SFDesignTokens.button()
        b.contentHorizontalAlignment = .leading
        b.layer.cornerRadius = 10
        b.layer.cornerCurve = .continuous
        b.backgroundColor = checked ? accentSoft : .clear
        let stack = UIStackView()
        stack.axis = .vertical
        stack.spacing = 1.5
        stack.isUserInteractionEnabled = false
        let t = UILabel()
        t.text = title
        t.font = .systemFont(ofSize: 13.5, weight: checked ? .semibold : .regular)
        t.textColor = checked ? accent : ink
        let s = UILabel()
        s.text = subtitle
        s.font = .systemFont(ofSize: 11)
        s.textColor = ink2
        stack.addArrangedSubview(t)
        stack.addArrangedSubview(s)
        stack.translatesAutoresizingMaskIntoConstraints = false
        b.addSubview(stack)
        NSLayoutConstraint.activate([
          b.heightAnchor.constraint(greaterThanOrEqualToConstant: 46),
          stack.leadingAnchor.constraint(equalTo: b.leadingAnchor, constant: 10),
          stack.trailingAnchor.constraint(equalTo: b.trailingAnchor, constant: -32),
          stack.topAnchor.constraint(equalTo: b.topAnchor, constant: 7),
          stack.bottomAnchor.constraint(equalTo: b.bottomAnchor, constant: -7),
        ])
        if checked {
          let ck = UIImageView(image: UIImage(systemName: "checkmark", withConfiguration: UIImage.SymbolConfiguration(pointSize: 12, weight: .bold)))
          ck.tintColor = accent
          ck.translatesAutoresizingMaskIntoConstraints = false
          b.addSubview(ck)
          NSLayoutConstraint.activate([
            ck.trailingAnchor.constraint(equalTo: b.trailingAnchor, constant: -10),
            ck.centerYAnchor.constraint(equalTo: b.centerYAnchor),
          ])
        }
        b.addAction(UIAction { _ in action() }, for: .touchUpInside)
        return b
      }
      func switchRow(title: String, isOn: Bool, onChange: @escaping (Bool) -> Void) -> UIStackView {
        let r = UIStackView()
        r.alignment = .center
        r.spacing = 8
        let l = UILabel()
        l.text = title
        l.font = .systemFont(ofSize: 13.5, weight: .regular)
        l.textColor = ink
        let sw = UISwitch()
        sw.isOn = isOn
        sw.onTintColor = accent
        sw.transform = CGAffineTransform(scaleX: 0.85, y: 0.85)
        sw.addAction(UIAction { _ in onChange(sw.isOn) }, for: .valueChanged)
        r.addArrangedSubview(l)
        r.addArrangedSubview(sw)
        r.heightAnchor.constraint(equalToConstant: 36).isActive = true
        return r
      }

      layersStack.addArrangedSubview(sectionLabel("当前绘制图层"))
      layersStack.addArrangedSubview(flatRow(title: "正式层", subtitle: "导出、推演与主呈现对象", checked: drawLayer == "formal") { [weak self] in
        guard let self, self.exec(["action": "set_draw_layer", "layer": "formal"]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
      })
      layersStack.addArrangedSubview(flatRow(title: "草图构造层", subtitle: "辅助圆、辅助线（受删除保护）", checked: drawLayer == "construction") { [weak self] in
        guard let self, self.exec(["action": "set_draw_layer", "layer": "construction"]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
      })

      layersStack.addArrangedSubview(hairlineView())
      layersStack.addArrangedSubview(sectionLabel("草图可见性"))
      let visSeg = UISegmentedControl(items: SketchVisibility.allCases.map { $0.title })
      visSeg.selectedSegmentIndex = constructionVis == "hidden" ? 2 : (constructionVis == "ghost" ? 1 : 0)
      visSeg.addAction(UIAction { [weak self] _ in
        guard let self else { return }
        let val = ["visible", "ghost", "hidden"][visSeg.selectedSegmentIndex]
        if self.exec(["action": "set_construction_vis", "vis": val]) != nil {
          self.updateMenu(); self.plot.refresh()
        }
      }, for: .valueChanged)
      layersStack.addArrangedSubview(visSeg)

      layersStack.addArrangedSubview(hairlineView())
      layersStack.addArrangedSubview(sectionLabel("解析与符号"))
      layersStack.addArrangedSubview(switchRow(title: "导数同步双视口", isOn: dualView) { [weak self] on in
        guard let self, self.exec(["action": "set_m11_options", "dualView": on]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
      })
      layersStack.addArrangedSubview(switchRow(title: "精确符号值", isOn: exactLabels) { [weak self] on in
        guard let self, self.exec(["action": "set_m11_options", "exactLabels": on]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
      })
      layersStack.addArrangedSubview(switchRow(title: "连续性防跳变追踪", isOn: continuityTracking) { [weak self] on in
        guard let self, self.exec(["action": "set_m11_options", "continuityTracking": on]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
      })

      layersStack.addArrangedSubview(sectionLabel("导演模式（边画边导 / 演播）"))
      let modeSeg = UISegmentedControl(items: ["关闭", "● 边画边导", "▶ 演播"])
      modeSeg.selectedSegmentIndex = directorMode == "author" ? 1 : (directorMode == "present" ? 2 : 0)
      modeSeg.accessibilityIdentifier = "layers.directorMode"
      modeSeg.addAction(UIAction { [weak self, weak modeSeg] _ in
        guard let self, let modeSeg else { return }
        let m = ["off", "author", "present"][max(0, modeSeg.selectedSegmentIndex)]
        guard self.exec(["action": "director_set_mode", "mode": m]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
      }, for: .valueChanged)
      layersStack.addArrangedSubview(modeSeg)
      layersStack.addArrangedSubview(switchRow(title: "自动淡化历史步骤", isOn: directorAutoDimming) { [weak self] on in
        guard let self, self.exec(["action": "director_set", "autoDimming": on]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
      })
      let autoBtn = SFDesignTokens.button()
      autoBtn.setTitle(directorBeats.isEmpty ? "自动拆分并启动分步推演" : "重新拆分步骤", for: .normal)
      autoBtn.setTitleColor(.white, for: .normal)
      autoBtn.backgroundColor = SFDesignTokens.primaryFill
      autoBtn.titleLabel?.font = .systemFont(ofSize: 13, weight: .semibold)
      autoBtn.layer.cornerRadius = 10
      autoBtn.layer.cornerCurve = .continuous
      autoBtn.heightAnchor.constraint(equalToConstant: 36).isActive = true
      autoBtn.addAction(UIAction { [weak self] _ in
        guard let self, self.exec(["action": "director_auto_split"]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
      }, for: .touchUpInside)
      layersStack.addArrangedSubview(autoBtn)

      for (idx, beat) in directorBeats.enumerated() {
        let title = beat["title"] as? String ?? "第 \(idx + 1) 步"
        let sub = beat["callout"] as? String ?? ""
        layersStack.addArrangedSubview(flatRow(title: "\(idx + 1) / \(directorBeats.count) · \(title)", subtitle: sub, checked: directorEnabled && directorBeat == idx) { [weak self] in
          guard let self, self.exec(["action": "director_set", "enabled": true, "beat": idx]) != nil else { return }
          self.updateMenu(); self.plot.refresh()
        })
      }
      if !directorBeats.isEmpty {
        let dirActionRow = UIStackView()
        dirActionRow.axis = .horizontal
        dirActionRow.spacing = 8
        dirActionRow.distribution = .fillEqually

        let addBeatBtn = SFDesignTokens.button()
        addBeatBtn.setTitle("添加当前对象", for: .normal)
        addBeatBtn.setTitleColor(accent, for: .normal)
        addBeatBtn.backgroundColor = accentSoft
        addBeatBtn.titleLabel?.font = .systemFont(ofSize: 12, weight: .semibold)
        addBeatBtn.layer.cornerRadius = 10
        addBeatBtn.layer.cornerCurve = .continuous
        addBeatBtn.heightAnchor.constraint(equalToConstant: 34).isActive = true
        addBeatBtn.addAction(UIAction { [weak self] _ in
          guard let self else { return }
          let focus: [String]
          if let sel = self.selectedKey { focus = [sel] }
          else { focus = self.curvesState.compactMap { $0["id"] as? String } }
          guard self.exec(["action": "director_add_beat", "focus": focus]) != nil else { return }
          self.updateMenu(); self.plot.refresh()
        }, for: .touchUpInside)

        let exitBtn = SFDesignTokens.button()
        exitBtn.setTitle(directorEnabled ? "退出导演模式" : "恢复导演模式", for: .normal)
        exitBtn.setTitleColor(accent, for: .normal)
        exitBtn.backgroundColor = accentSoft
        exitBtn.titleLabel?.font = .systemFont(ofSize: 12, weight: .semibold)
        exitBtn.layer.cornerRadius = 10
        exitBtn.layer.cornerCurve = .continuous
        exitBtn.heightAnchor.constraint(equalToConstant: 34).isActive = true
        exitBtn.addAction(UIAction { [weak self] _ in
          guard let self, self.exec(["action": "director_set", "enabled": !self.directorEnabled]) != nil else { return }
          self.updateMenu(); self.plot.refresh()
        }, for: .touchUpInside)

        dirActionRow.addArrangedSubview(addBeatBtn)
        dirActionRow.addArrangedSubview(exitBtn)
        layersStack.addArrangedSubview(dirActionRow)
      }

      // m12 / m13 Interactive Geometry Labs
      layersStack.addArrangedSubview(hairlineView())
      layersStack.addArrangedSubview(sectionLabel("动态与立体实验室"))
      let lab3DBtn = SFDesignTokens.button(configuration: .tinted(), primaryAction: UIAction { [weak self] _ in
        self?.present3DLab()
      })
      var cfg3D = UIButton.Configuration.tinted()
      cfg3D.title = "3D 矢量消隐与展开"
      cfg3D.image = UIImage(systemName: "cube.transparent")
      cfg3D.imagePadding = 8
      cfg3D.baseForegroundColor = accent
      cfg3D.baseBackgroundColor = accentSoft
      cfg3D.cornerStyle = .medium
      cfg3D.contentInsets = NSDirectionalEdgeInsets(top: 9, leading: 12, bottom: 9, trailing: 12)
      lab3DBtn.configuration = cfg3D
      lab3DBtn.contentHorizontalAlignment = .leading
      lab3DBtn.accessibilityIdentifier = "layers.open3D"
      layersStack.addArrangedSubview(lab3DBtn)

      let labDynBtn = SFDesignTokens.button(configuration: .tinted(), primaryAction: UIAction { [weak self] _ in
        self?.presentDynLab()
      })
      var cfgDyn = UIButton.Configuration.tinted()
      cfgDyn.title = "自由表达式与联动扫频"
      cfgDyn.image = UIImage(systemName: "function")
      cfgDyn.imagePadding = 8
      cfgDyn.baseForegroundColor = violetInk
      cfgDyn.baseBackgroundColor = violetSoft
      cfgDyn.cornerStyle = .medium
      cfgDyn.contentInsets = NSDirectionalEdgeInsets(top: 9, leading: 12, bottom: 9, trailing: 12)
      labDynBtn.configuration = cfgDyn
      labDynBtn.contentHorizontalAlignment = .leading
      labDynBtn.accessibilityIdentifier = "layers.openDynLab"
      layersStack.addArrangedSubview(labDynBtn)

      // m14: One-tap canonical SSOT full-chain demo (Beat 1 clean -> Beat 2 anchor birth -> Beat 3 auto dual viewport)
      let ssotBtn = SFDesignTokens.button(configuration: .tinted(), primaryAction: UIAction { [weak self] _ in
        guard let self, self.exec(["action": "load_ssot_demo"]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
        self.setHint("已载入分镜×草图×双视口联动演示")
      })
      var cfgSSOT = UIButton.Configuration.tinted()
      cfgSSOT.title = "载入 SSOT 全链路联动演示"
      cfgSSOT.image = UIImage(systemName: "rectangle.stack.badge.play")
      cfgSSOT.imagePadding = 8
      cfgSSOT.baseForegroundColor = accent
      cfgSSOT.baseBackgroundColor = accentSoft
      cfgSSOT.cornerStyle = .medium
      cfgSSOT.contentInsets = NSDirectionalEdgeInsets(top: 9, leading: 12, bottom: 9, trailing: 12)
      ssotBtn.configuration = cfgSSOT
      ssotBtn.contentHorizontalAlignment = .leading
      ssotBtn.accessibilityIdentifier = "layers.loadSSOTDemo"
      layersStack.addArrangedSubview(ssotBtn)
    }

    @objc private func resizeDock(_ g: UIPanGestureRecognizer) {
      if g.state == .began { initialWidth = panelWidth }
      panelWidth = max(300, min(420, initialWidth - g.translation(in: view).x))
      view.setNeedsLayout()
    }

    @objc private func resetDockWidth() {
      panelWidth = 342
      view.setNeedsLayout()
    }

    // MARK: - Tool Selection & Construction Flow
    @objc private func multiTap(_ gesture: UITapGestureRecognizer) {
      guard pencilPress == nil else { return }
      let key = gesture.numberOfTouchesRequired == 2 ? SMDisplayPreferences.twoTap : SMDisplayPreferences.threeTap
      switch SMDisplayPreferences.shortcut(key) {
      case 1: plot.preview = nil; chooseTool("move")
      case 2: toggleAllOverlays()
      case 3: undoEdit()
      case 4: redoEdit()
      default: break
      }
    }

    private func chooseTool(_ id: String) {
      plot.assist.clear()
      pencilPick = nil
      pause()
      constructionPalette.dismiss()
      if id != "noteText" {
        view.endEditing(true)
      }
      attachingNode = nil
      if selectedKey != nil && !["move", "select"].contains(id) {
        runBoard(["action": "select"])
      }
      selectedTool = id
      picks.removeAll()
      penPoints.removeAll()
      _ = exec(["action": "clear_draft"])
      if let spec = MathCatalog.numericSpecs[id] {
        amountField.text = String(format: "%g", spec.1)
      }
      if let def = MathCatalog.toolByID[id] {
        setHint("\(def.title)  ·  \(def.help)")
      }
      refreshTools()
      syncStatusBar()
      plot.refresh()
    }

    private func stepBackPick() {
      guard !picks.isEmpty else { return }
      picks.removeLast()
      pushDraft(cursor: nil)
      syncStatusBar()
      setHint(picks.isEmpty ? (MathCatalog.toolByID[selectedTool]?.help ?? "") : "已退回上一步，请继续选点")
      plot.refresh()
    }

    private func finishMultiTool() {
      let minCount = selectedTool == "many" ? 3 : 2
      guard picks.count >= minCount else {
        setHint("至少选择 \(minCount) 个点")
        return
      }
      commitTool(picks: picks)
    }

    private func commitTool(picks chosen: [[String: Any]]) {
      let value = Double(amountField.text ?? "") ?? MathCatalog.numericSpecs[selectedTool]?.1 ?? 0
      var payload: [String: Any] = [
        "action": "tool",
        "tool": selectedTool,
        "picks": chosen,
        "value": value,
        "text": noteField.text ?? "",
        "radius": plot.radius / plot.zoom,
        "view": plot.viewBox(),
      ]
      if selectedTool == "pen" {
        payload["stroke"] = penPoints
      }
      if let res = exec(payload), res["ok"] as? Bool == true {
        picks.removeAll()
        penPoints.removeAll()
        updateMenu()
        plot.refresh()
        if selectedTool == "fold" {
          showNewFold(at: plot.convert(dragStartScreen, to: stage.micro))
        } else {
          setHint("已完成\(MathCatalog.toolByID[selectedTool]?.title ?? "") · 可撤销")
        }
      } else {
        picks.removeAll()
        penPoints.removeAll()
        _ = exec(["action": "clear_draft"])
        plot.refresh()
        syncStatusBar()
      }
    }

    private func pushDraft(cursor: CGPoint?, stroke: [[Double]]? = nil) {
      if picks.isEmpty && penPoints.isEmpty {
        _ = exec(["action": "clear_draft"])
        return
      }
      var payload: [String: Any] = [
        "action": "draft",
        "tool": selectedTool,
        "picks": picks,
        "stroke": stroke ?? penPoints,
      ]
      if let cursor { payload["cursor"] = [cursor.x, cursor.y] }
      _ = exec(payload)
    }

    // MARK: - Parameters & Orbit Playback
    private func configureParameters() {
      playback.setImage(UIImage(systemName: "play.fill"), for: .normal)
      playback.accessibilityLabel = "播放参数"
      playback.tintColor = accent
      playback.addTarget(self, action: #selector(play), for: .touchUpInside)
      playback.widthAnchor.constraint(equalToConstant: 30).isActive = true
      playback.heightAnchor.constraint(equalToConstant: 32).isActive = true

      rangeBtn.setTitle("范围", for: .normal)
      rangeBtn.setTitleColor(ink2, for: .normal)
      rangeBtn.titleLabel?.font = .systemFont(ofSize: 11, weight: .medium)
      rangeBtn.backgroundColor = subtleBg
      rangeBtn.layer.cornerRadius = 6
      rangeBtn.layer.cornerCurve = .continuous
      rangeBtn.layer.borderWidth = hairlineWidth
      rangeBtn.layer.borderColor = hairline.cgColor
      rangeBtn.widthAnchor.constraint(equalToConstant: 36).isActive = true
      rangeBtn.heightAnchor.constraint(equalToConstant: 24).isActive = true
      rangeBtn.addAction(UIAction { [weak self] _ in self?.editRange() }, for: .touchUpInside)

      parameterBar.spacing = 3
      parameterBar.isHidden = true
      parameterBar.alignment = .center
      parameterBar.backgroundColor = .clear
      parameterBar.isLayoutMarginsRelativeArrangement = true
      parameterBar.layoutMargins = UIEdgeInsets(top: 4, left: 8, bottom: 4, right: 8)
      parameterButton.showsMenuAsPrimaryAction = true
      parameterButton.setTitleColor(ink, for: .normal)
      parameterButton.widthAnchor.constraint(equalToConstant: 64).isActive = true
      parameterButton.titleLabel?.font = .monospacedDigitSystemFont(ofSize: 12.5, weight: .medium)
      parameterButton.titleLabel?.adjustsFontSizeToFitWidth = true
      parameterButton.titleLabel?.minimumScaleFactor = 0.65
      parameterButton.accessibilityIdentifier = "parameter"
      parameterBar.addArrangedSubview(parameterButton)

      let minusBtn = SFDesignTokens.button()
      minusBtn.setImage(MathSVGIcon.image(path: MathSVGIcon.minusCircle, size: 17, lineWidth: 1.7), for: .normal)
      minusBtn.tintColor = ink3
      minusBtn.accessibilityLabel = "减小参数"
      minusBtn.widthAnchor.constraint(equalToConstant: 24).isActive = true
      minusBtn.heightAnchor.constraint(equalToConstant: 32).isActive = true
      minusBtn.addAction(UIAction { [weak self] _ in self?.stepParameter(-1) }, for: .touchUpInside)

      let plusBtn = SFDesignTokens.button()
      plusBtn.setImage(UIImage(systemName: "plus.circle"), for: .normal)
      plusBtn.tintColor = ink3
      plusBtn.accessibilityLabel = "增大参数"
      plusBtn.widthAnchor.constraint(equalToConstant: 24).isActive = true
      plusBtn.heightAnchor.constraint(equalToConstant: 32).isActive = true
      plusBtn.addAction(UIAction { [weak self] _ in self?.stepParameter(1) }, for: .touchUpInside)

      parameterBar.addArrangedSubview(minusBtn)
      parameterBar.addArrangedSubview(slider)
      parameterBar.addArrangedSubview(plusBtn)
      parameterBar.addArrangedSubview(playback)
      parameterBar.addArrangedSubview(rangeBtn)

      slider.accessibilityIdentifier = "parameter-slider"
      slider.minimumTrackTintColor = accent
      slider.addTarget(self, action: #selector(slideChanged), for: .valueChanged)
      slider.addTarget(self, action: #selector(slideEnded), for: [.touchUpInside, .touchUpOutside])
      slider.addTarget(self, action: #selector(cancelSlide), for: .touchCancel)

      probe.text = "2"
      probe.accessibilityLabel = "取值横坐标"
      probe.keyboardType = .numbersAndPunctuation
      probe.borderStyle = .roundedRect
      probe.font = .monospacedDigitSystemFont(ofSize: 12, weight: .regular)
      probe.addTarget(self, action: #selector(updateReadout), for: .editingChanged)
      let pw = probe.widthAnchor.constraint(equalToConstant: 46)
      pw.priority = .defaultHigh
      pw.isActive = true
      readout.adjustsFontSizeToFitWidth = true
      readout.textColor = ink
      readout.font = .monospacedDigitSystemFont(ofSize: 12.5, weight: .medium)
    }

    private func setupMotion() {
      motion.isHidden = true
      motion.spacing = 4
      motion.isLayoutMarginsRelativeArrangement = true
      motion.layoutMargins = UIEdgeInsets(top: 3, left: 8, bottom: 3, right: 8)
      phaseLabel.accessibilityIdentifier = "phase"
      phaseLabel.font = .monospacedDigitSystemFont(ofSize: 11, weight: .regular)
      phaseLabel.textColor = ink2
      driverButton.showsMenuAsPrimaryAction = true
      locusButton.showsMenuAsPrimaryAction = true
      locusButton.setTitle("生成轨迹", for: .normal)
      orbitButton.setTitle("播放动点", for: .normal)
      orbitButton.addAction(
        UIAction { [weak self] _ in
          guard let self else { return }
          if self.clock != nil { self.pause(); return }
          guard !self.sliding, self.session.apply(32, slot: Int32(self.driver)) else { return }
          self.orbiting = true
          self.startClock()
        }, for: .touchUpInside)
      let clear = SFDesignTokens.button()
      clear.setTitle("清除尾迹", for: .normal)
      clear.addAction(
        UIAction { [weak self] _ in
          _ = self?.session.apply(34)
          self?.plot.refresh()
        }, for: .touchUpInside)
      for item in [driverButton, orbitButton, phaseLabel, locusButton, clear] as [UIView] {
        if let b = item as? UIButton {
          b.setTitleColor(accent, for: .normal)
          b.titleLabel?.font = .systemFont(ofSize: 11.5, weight: .medium)
          b.titleLabel?.adjustsFontSizeToFitWidth = true
          b.titleLabel?.minimumScaleFactor = 0.65
        }
        motion.addArrangedSubview(item)
      }
    }

    private func updateMotion() {
      let drivers = nodesState.indices.filter { nodesState[$0]["isDriver"] as? Bool == true }
      motion.isHidden = drivers.isEmpty
      guard let first = drivers.first else { return }
      if !drivers.contains(driver) { driver = first }
      func name(_ i: Int) -> String { nodesState[i]["name"] as? String ?? "点 #\(i + 1)" }
      driverButton.setTitle(name(driver), for: .normal)
      driverButton.menu = UIMenu(
        children: drivers.map { i in
          UIAction(title: name(i)) { [weak self] _ in
            self?.driver = i
            self?.updateMotion()
          }
        })
      let nums = nodesState[driver]["nums"] as? [Double] ?? []
      phaseLabel.text = String(format: "t = %.6f", nums.count >= 3 ? nums[2] : 0)
      let targets = nodesState.indices.filter { i in
        (nodesState[i]["type"] as? String) == "midpoint"
          && ((nodesState[i]["nums"] as? [Double])?.contains { Int($0) == driver } ?? false)
      }
      locusButton.isHidden = targets.isEmpty
      locusButton.menu = UIMenu(
        children: targets.map { i in
          UIAction(title: name(i)) { [weak self] _ in
            guard let self else { return }
            self.changed(self.session.apply(31, CGPoint(x: Double(i), y: 0), slot: Int32(self.driver)))
          }
        })
    }

    @objc private func play() {
      if clock != nil { pause(); return }
      guard !sliding, parameters.indices.contains(selectedParameter),
        session.apply(24, slot: Int32(selectedParameter))
      else { return }
      sliding = true
      startClock()
    }

    private func startClock() {
      let target = ClockTarget()
      target.owner = self
      let link = CADisplayLink(target: target, selector: #selector(ClockTarget.step))
      link.preferredFramesPerSecond = view.window?.screen.maximumFramesPerSecond ?? 60
      clock = link
      started = nil
      for item in parameterBar.arrangedSubviews where item !== playback {
        item.isUserInteractionEnabled = false
      }
      driverButton.isEnabled = false
      locusButton.isEnabled = false
      playback.isEnabled = !orbiting
      orbitButton.isEnabled = orbiting
      if orbiting {
        orbitButton.setTitle("暂停动点", for: .normal)
      } else {
        playback.setImage(UIImage(systemName: "pause.fill"), for: .normal)
        playback.accessibilityLabel = "暂停参数"
      }
      syncStatusBar()
      link.add(to: .main, forMode: .common)
    }

    private func advance(_ link: CADisplayLink) {
      guard plot.window != nil, !plot.isHidden,
        view.window?.windowScene?.activationState == .foregroundActive
      else { pause(); return }
      if started == nil { started = link.timestamp }
      let value = sf_math_tick(session.id, session.revision, link.timestamp - (started ?? link.timestamp))
      guard value.isFinite else { pause(); return }
      if orbiting {
        phaseLabel.text = String(format: "t = %.6f", value)
        plot.refresh()
        return
      }
      if Float(value) != slider.value {
        slider.value = Float(value)
        parameterButton.setTitle(
          String(format: "%@ = %.8g", parameters[selectedParameter].name, value), for: .normal)
        updateReadout()
        plot.refresh()
      }
    }

    @objc private func pause() {
      guard let clock else { return }
      clock.invalidate()
      self.clock = nil
      driverButton.isEnabled = true
      locusButton.isEnabled = true
      orbitButton.isEnabled = true
      playback.isEnabled = true
      for item in parameterBar.arrangedSubviews { item.isUserInteractionEnabled = true }
      if orbiting {
        orbiting = false
        orbitButton.setTitle("播放动点", for: .normal)
        _ = session.apply(33)
        updateMenu()
        plot.refresh()
      } else {
        playback.setImage(UIImage(systemName: "play.fill"), for: .normal)
        playback.accessibilityLabel = "播放参数"
        slideEnded()
      }
      syncStatusBar()
    }

    private func editRange() {
      guard parameters.indices.contains(selectedParameter) else { return }
      let p = parameters[selectedParameter]
      let alert = UIAlertController(
        title: p.name + " · 参数范围", message: "最小值、最大值、步长、当前值", preferredStyle: .alert)
      for (name, value) in zip(["最小值", "最大值", "步长", "当前值"], [p.low, p.high, p.step, p.value]) {
        alert.addTextField { field in
          field.text = String(value)
          field.accessibilityLabel = name
          field.placeholder = name
          field.keyboardType = .numbersAndPunctuation
        }
      }
      alert.addAction(UIAlertAction(title: "取消", style: .cancel))
      let revision = session.revision
      alert.addAction(
        UIAlertAction(title: "应用", style: .default) { [weak self, weak alert] _ in
          guard let self, self.session.revision == revision,
            let values = alert?.textFields?.compactMap({ Double($0.text ?? "") })
          else { return }
          guard values.count == 4,
            self.session.apply(
              29, CGPoint(x: values[0], y: values[1]), CGPoint(x: values[2], y: values[3]),
              slot: Int32(self.selectedParameter))
          else {
            self.setHint("范围或步长无效，原参数已保留")
            return
          }
          self.updateMenu()
          self.plot.refresh()
        })
      present(alert, animated: true)
    }

    @objc private func updateReadout() {
      guard let x = Double(probe.text ?? ""), x.isFinite else {
        readout.text = "—"
        return
      }
      let i = max(0, Int(slot))
      guard curvesState.indices.contains(i) else {
        readout.text = "—"
        return
      }
      let y = sf_math_eval(session.id, UInt32(i), x)
      readout.text = y.isFinite ? String(format: "f%d(x) = %.8g", i + 1, y) : "未定义"
    }

    private func selectParameter(_ i: Int) {
      guard parameters.indices.contains(i) else { return }
      selectedParameter = i
      let p = parameters[i]
      slider.minimumValue = Float(p.low)
      slider.maximumValue = Float(p.high)
      slider.value = Float(p.value)
      slider.accessibilityLabel = p.name
      parameterButton.setTitle(String(format: "%@ = %.8g", p.name, p.value), for: .normal)
      updateReadout()
    }

    private func stepParameter(_ delta: Int) {
      guard parameters.indices.contains(selectedParameter) else { return }
      let p = parameters[selectedParameter]
      changeParameter(p.value + Double(delta) * p.step)
      slideEnded()
    }

    @objc private func slideChanged() {
      changeParameter(Double(slider.value))
      if !slider.isTracking { slideEnded() }
    }

    private func changeParameter(_ value: Double) {
      guard parameters.indices.contains(selectedParameter) else { return }
      if !sliding { sliding = session.apply(24, slot: Int32(selectedParameter)) }
      guard sliding, session.apply(25, CGPoint(x: value, y: 0)) else {
        cancelSlide()
        return
      }
      updateReadout()
      plot.refresh()
    }

    @objc private func slideEnded() {
      guard sliding else { return }
      sliding = false
      _ = session.apply(26)
      updateMenu()
      plot.refresh()
    }

    @objc private func cancelSlide() {
      guard sliding else { return }
      sliding = false
      _ = session.apply(27)
      selectParameter(selectedParameter)
      objects.reloadData()
      plot.refresh()
    }

    // MARK: - Rust State Sync & Menus
    private func exec(_ payload: [String: Any]) -> [String: Any]? {
      guard let res = session.exec(payload) else { return nil }
      if res["ok"] as? Bool == false, let msg = res["error"] as? String {
        setHint(msg)
        return nil
      }
      return res
    }

    private func refreshDisplay() {
      undoTopBtn.isEnabled = canUndo
      undoTopBtn.alpha = canUndo ? 1 : 0.62
      redoTopBtn.isEnabled = canRedo
      redoTopBtn.alpha = canRedo ? 1 : 0.62
      plot.axesVisible = showAxes
      brandPanel?.update(brandState)
      let sketching = drawLayer == "construction"
      sketchButton.configuration = boardPill("草图", symbol: "pencil.and.outline",
        color: sketching ? accent : ink2, fill: sketching ? accentSoft : .clear)
      sketchButton.accessibilityTraits = sketching ? [.button, .selected] : .button
      let visibility = SketchVisibility(rawValue: constructionVis) ?? .visible
      visibilityButton.configuration = boardPill(visibility.title, symbol: visibility.symbol, color: ink2)
      visibilityButton.accessibilityLabel = "草图" + visibility.title
      visibilityButton.accessibilityHint = visibility == .hidden ? "轻点全亮，长按临时查看" : "轻点切换草图可见性"
      syncHUD()
      syncPresentation()
      if activeTab == 2 { rebuildLayersTab() }
      updateDirectorBar()
      syncDerivSurface()
    }


    private enum SketchVisibility: String, CaseIterable {
      case visible, ghost, hidden
      var title: String {
        switch self { case .visible: return "全亮"; case .ghost: return "透视"; case .hidden: return "隐藏" }
      }
      var symbol: String {
        switch self { case .visible: return "eye"; case .ghost: return "circle.lefthalf.filled"; case .hidden: return "eye.slash" }
      }
    }

    private func boardPill(_ title: String, symbol: String, color: UIColor, fill: UIColor = .clear) -> UIButton.Configuration {
      var cfg = UIButton.Configuration.plain()
      cfg.title = title
      cfg.image = UIImage(systemName: symbol, withConfiguration: UIImage.SymbolConfiguration(pointSize: 14, weight: .medium))
      cfg.imagePadding = 5
      cfg.contentInsets = .init(top: 0, leading: 9, bottom: 0, trailing: 9)
      cfg.baseForegroundColor = color
      cfg.background.backgroundColor = fill
      cfg.cornerStyle = .capsule
      cfg.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
        var attrs = $0
        attrs.font = .monospacedDigitSystemFont(ofSize: 13, weight: .semibold)
        return attrs
      }
      return cfg
    }

    private func updateDirectorBar() {
      guard directorEnabled, !directorBeats.isEmpty else {
        return
      }
      let idx = min(max(0, directorBeat), directorBeats.count - 1)
      let beat = directorBeats[idx]
      let title = beat["title"] as? String ?? "第 \(idx + 1) 步"
      let callout = beat["callout"] as? String ?? ""
      let isAuthor = (directorMode == "author")
      let prefix = isAuthor ? "● " : ""
      let tAttr = NSMutableAttributedString(string: prefix, attributes: [
        .foregroundColor: UIColor.systemRed,
        .font: UIFont.systemFont(ofSize: 11, weight: .bold),
      ])
      tAttr.append(NSAttributedString(string: "\(idx + 1) / \(directorBeats.count) · \(title)", attributes: [
        .foregroundColor: ink,
        .font: UIFont.systemFont(ofSize: 12, weight: .semibold),
      ]))
      directorTitleLabel.attributedText = tAttr
      if presentingBeat { directorTitleLabel.text = "镜 \(idx+1) / \(directorBeats.count)" }
      directorSubLabel.text = isAuthor
        ? (onlyThisBeat ? "新绘制自动仅本镜显示" : "新绘制图元自动归入本镜")
        : (callout.isEmpty ? (directorAutoDimming ? "自动淡化历史步骤" : "演示中") : callout)


      directorDotsStack.arrangedSubviews.forEach { $0.removeFromSuperview() }
      let start = max(0, min(idx - 2, directorBeats.count - 6))
      for i in start..<min(start + 6, directorBeats.count) {
        let target = UIButton(type: .custom)
        target.accessibilityLabel = "第 \(i + 1) 镜"
        target.accessibilityTraits = i == idx ? [.button, .selected] : .button
        target.addAction(UIAction { [weak self] _ in
          guard let self, self.exec(["action": "director_set", "beat": i]) != nil else { return }
          self.updateMenu()
          self.plot.refresh()
        }, for: .touchUpInside)
        target.configuration = boardPill(String(i + 1), symbol: "film",
          color: i == idx ? .white : ink2, fill: i == idx ? accent : .clear)
        target.heightAnchor.constraint(equalToConstant: 36).isActive = true
        directorDotsStack.addArrangedSubview(target)
      }
      directorPrevBtn.isEnabled = idx > 0
      directorPrevBtn.alpha = idx > 0 ? 1 : 0.62
      directorNextBtn.isEnabled = idx + 1 < directorBeats.count
      directorNextBtn.alpha = idx + 1 < directorBeats.count ? 1 : 0.62
    }

    private func syncDerivSurface() {
      guard dualView, !scan.open, !curvesState.isEmpty else { return }
      let ci = min(max(0, dualViewCurve), curvesState.count - 1)
      derivSurface.curveIndex = UInt32(ci)
      derivSurface.centerX = plot.centerWorld.x
      derivSurface.zoom = plot.zoom
      derivSurface.paperTheme = plot.paperTheme
      let c = curvesState[ci]
      let isSecond = derivOrder >= 2
      let sym = isSecond
        ? (c["symbolicDerivative2"] as? String ?? "")
        : (c["symbolicDerivative"] as? String ?? "")
      let prime = isSecond ? "″" : "′"
      if var dcCfg = derivCurveBtn.configuration {
        dcCfg.title = "f\(ci + 1)\(prime)(x)"
        dcCfg.baseForegroundColor = .label
        dcCfg.background.backgroundColor = .clear
        derivCurveBtn.configuration = dcCfg
      }
      if var oCfg = derivOrderBtn.configuration {
        oCfg.title = isSecond ? "f″" : "f′"
        oCfg.baseForegroundColor = .label
        oCfg.background.backgroundColor = .clear
        derivOrderBtn.configuration = oCfg
      }
      derivTitleLabel.textColor = .label
      derivCurveBtn.menu = UIMenu(children: curvesState.enumerated().map { idx, item in
        let raw = item["raw"] as? String ?? "f\(idx + 1)"
        return UIAction(title: "f\(idx + 1)\(prime)(x) · \(raw)", state: idx == ci ? .on : .off) { [weak self] _ in
          guard let self, self.exec(["action": "set_m11_options", "dualViewCurve": idx]) != nil else { return }
          self.updateMenu()
        }
      })
      derivTitleLabel.text = sym.isEmpty ? (isSecond ? "二阶导函数" : "导函数") : "= \(sym)"
      updateDerivReadout()
      derivSurface.render()
    }

    private func updateDerivReadout() {
      let isSecond = derivOrder >= 2
      guard !curvesState.isEmpty, let wx = derivCursorX else {
        derivReadoutLabel.text = isSecond ? "滑动查看 f″(x)" : "滑动查看 f′(x)"
        return
      }
      let ci = min(max(0, dualViewCurve), curvesState.count - 1)
      let eps = max(1e-4, 4e-4 / max(plot.zoom, 1) * 60)
      if isSecond {
        let yp = sf_math_eval(session.id, UInt32(ci), wx + eps)
        let yc = sf_math_eval(session.id, UInt32(ci), wx)
        let ym = sf_math_eval(session.id, UInt32(ci), wx - eps)
        if yp.isFinite && yc.isFinite && ym.isFinite {
          let d2 = (yp - 2 * yc + ym) / (eps * eps)
          derivReadoutLabel.text = String(format: "x=%.2f  f″=%.2f", wx, d2)
        } else {
          derivReadoutLabel.text = String(format: "x=%.2f  无定义", wx)
        }
      } else {
        let y1 = sf_math_eval(session.id, UInt32(ci), wx + eps)
        let y0 = sf_math_eval(session.id, UInt32(ci), wx - eps)
        if y1.isFinite && y0.isFinite {
          let dy = (y1 - y0) / (2 * eps)
          derivReadoutLabel.text = String(format: "x=%.2f  f′=%.2f", wx, dy)
        } else {
          derivReadoutLabel.text = String(format: "x=%.2f  无定义", wx)
        }
      }
    }

    private func deleteWithGuard(_ key: String) {
      guard let res = session.exec(["action": "delete", "key": key]) else { return }
      if res["ok"] as? Bool == true {
        if selectedKey == key { selectedKey = nil }
        updateMenu(); plot.refresh()
        setHint("已删除 · 可撤销")
        return
      }
      if res["guarded"] as? Bool == true {
        let affected = res["affected"] as? [String] ?? []
        let isCross = res["crossBeat"] as? Bool ?? false
        let title = isCross ? "跨镜防误删保护" : "草图防误删保护"
        let msg = isCross
          ? "后续分镜正依赖以下 \(affected.count) 个对象（\(affected.prefix(4).joined(separator: ", "))），建议仅在本镜退场（Dismiss）："
          : "该草图对象支撑 \(affected.count) 个正式对象（\(affected.prefix(4).joined(separator: ", "))），建议改为隐藏草图层："
        let alert = UIAlertController(title: title, message: msg, preferredStyle: .alert)
        if isCross {
          alert.addAction(UIAlertAction(title: "仅本镜退场（推荐）", style: .default) { [weak self] _ in
            guard let self, self.exec(["action": "director_dismiss_item", "key": key]) != nil else { return }
            self.updateMenu(); self.plot.refresh()
            self.setHint("已仅在本镜隐藏，后续分镜保持完整")
          })
        } else {
          alert.addAction(UIAlertAction(title: "改为隐藏草图层（推荐）", style: .default) { [weak self] _ in
            guard let self, self.exec(["action": "set_construction_vis", "vis": "hidden"]) != nil else { return }
            self.updateMenu(); self.plot.refresh()
            self.setHint("已改为隐藏草图层，所有正式图形均已保留")
          })
        }
        alert.addAction(UIAlertAction(title: "取消", style: .cancel))
        alert.addAction(UIAlertAction(title: "确认级联删除", style: .destructive) { [weak self] _ in
          guard let self, self.exec(["action": "delete", "key": key, "force": true]) != nil else { return }
          if self.selectedKey == key { self.selectedKey = nil }
          self.updateMenu(); self.plot.refresh()
          self.setHint("已级联删除 · 可撤销")
        })
        present(alert, animated: true)
        return
      }
      if let msg = res["error"] as? String { setHint(msg) }
    }

    private func updateMenu() {
      guard let st = session.state(view: plot.viewBox()) else { return }
      curvesState = st["curves"] as? [[String: Any]] ?? []
      nodesState = st["nodes"] as? [[String: Any]] ?? []
      algebraSections = [[], []]
      for (index, item) in (curvesState + nodesState).enumerated() {
        algebraSections[item["layer"] as? String == "construction" ? 1 : 0].append(index)
      }
      autoMark = st["autoMark"] as? Bool ?? true
      compassMode = st["compassMode"] as? Int ?? 0
      showGrid = st["grid"] as? Bool ?? true
      showAxes = st["axes"] as? Bool ?? true
      snapGrid = st["snapGrid"] as? Bool ?? false
      angleDeg = (st["angleUnit"] as? String) == "deg"
      canUndo = st["canUndo"] as? Bool ?? false
      canRedo = st["canRedo"] as? Bool ?? false
      selectedKey = st["selected"] as? String
      drawLayer = st["drawLayer"] as? String ?? "formal"
      constructionVis = st["constructionVis"] as? String ?? "visible"
      exactLabels = st["exactLabels"] as? Bool ?? false
      let nextDual = st["dualView"] as? Bool ?? false
      if nextDual && !dualView { scan.close(); if view.bounds.width < 1500 { collapsed = true } }
      dualView = nextDual
      dualViewCurve = st["dualViewCurve"] as? Int ?? 0
      derivOrder = st["derivOrder"] as? Int ?? 1
      continuityTracking = st["continuityTracking"] as? Bool ?? true
      if let dir = st["director"] as? [String: Any] {
        directorEnabled = dir["enabled"] as? Bool ?? false
        directorMode = dir["mode"] as? String ?? (directorEnabled ? "present" : "off")
        onlyThisBeat = dir["onlyThisBeat"] as? Bool ?? false
        directorAutoDimming = dir["autoDimming"] as? Bool ?? true
        directorDirty = dir["dirty"] as? Bool ?? false
        directorBeat = dir["beat"] as? Int ?? 0
        directorBeats = dir["beats"] as? [[String: Any]] ?? []
      }
      pinnedFormulas = st["pinnedFormulas"] as? [[String: Any]] ?? []
      view.setNeedsLayout()

      if let sRows = st["sliders"] as? [[Any]], !sliding {
        parameters = sRows.compactMap { row in
          guard row.count == 5, let name = row[0] as? String,
            let v = row[1] as? Double, let lo = row[2] as? Double,
            let hi = row[3] as? Double, let step = row[4] as? Double
          else { return nil }
          return Parameter(name: name, value: v, low: lo, high: hi, step: step)
        }
        parameterBar.isHidden = parameters.isEmpty
        if !parameters.isEmpty {
          parameterButton.menu = UIMenu(
            children: parameters.enumerated().map { i, p in
              UIAction(title: p.name) { [weak self] _ in self?.selectParameter(i) }
            } + [UIAction(title: "设置范围与步长") { [weak self] _ in self?.editRange() }])
          selectParameter(min(selectedParameter, parameters.count - 1))
        }
      }

      let hasExplicit = curvesState.contains { ($0["kind"] as? Int ?? 0) == 0 }
      probeBar.isHidden = !hasExplicit || dualView
      if hasExplicit { updateReadout() }

      let formulas = curvesState.compactMap { $0["raw"] as? String }
      let edits: [UIMenuElement] = (["新增"] + formulas).enumerated().map { i, text in
        UIAction(title: text) { [weak self] _ in
          self?.slot = Int32(i - 1)
          self?.updateReadout()
          self?.input.text = i == 0 ? "" : text
          self?.selector.setTitle(i == 0 ? "＋" : "f\(i)", for: .normal)
        }
      }
      let templatesMenu = UIMenu(
        title: "快速模板",
        children: MathCatalog.snippets.map { s in
          UIAction(title: "\(s.title)  (\(s.tag))") { [weak self] _ in
            guard let self else { return }
            self.slot = -1
            self.selector.setTitle("＋", for: .normal)
            self.input.text = s.snippet
            self.input.becomeFirstResponder()
          }
        })
      let analysisMenus = curvesState.enumerated().compactMap { i, c -> UIMenu? in
        guard (c["kind"] as? Int ?? 0) == 0, let formula = c["raw"] as? String else { return nil }
        return UIMenu(
          title: "分析 · " + formula,
          children: ["零点", "极值点", "切线", "定积分", "查看结果", "绘制导函数"].enumerated().map { j, title in
            UIAction(title: title) { [weak self] _ in
              guard let self else { return }
              if j == 5 {
                self.pause()
                self.changed(self.session.apply(35, slot: Int32(i)))
              } else {
                self.analyze(Int32(i), UInt32(j + 20), title)
              }
            }
          })
      }
      selector.menu = UIMenu(children: edits + analysisMenus + [templatesMenu])
      propertiesBtn.menu = selector.menu

      if let algTab = pages.arrangedSubviews[0] as? UIButton {
        let total = curvesState.count + nodesState.count
        var cfg = algTab.configuration ?? UIButton.Configuration.plain()
        cfg.title = "代数"
        algTab.configuration = cfg
        algTab.accessibilityValue = "\(total)"
      }
      updateMotion()
      refreshDisplay()
      objects.reloadData()
      if input.isFirstResponder, let footer = objects.tableFooterView {
        objects.scrollRectToVisible(footer.frame, animated: false)
      }
      view.setNeedsLayout()
    }

    private func promptPointCoords(_ idx: Int) {
      let alert = UIAlertController(title: "修改坐标", message: nil, preferredStyle: .alert)
      let xVal = nodesState.indices.contains(idx) ? (nodesState[idx]["x"] as? Double ?? 0) : 0
      let yVal = nodesState.indices.contains(idx) ? (nodesState[idx]["y"] as? Double ?? 0) : 0
      alert.addTextField { $0.text = String(format: "%g", xVal); $0.placeholder = "x"; $0.keyboardType = .numbersAndPunctuation }
      alert.addTextField { $0.text = String(format: "%g", yVal); $0.placeholder = "y"; $0.keyboardType = .numbersAndPunctuation }
      alert.addAction(UIAlertAction(title: "取消", style: .cancel))
      alert.addAction(UIAlertAction(title: "应用", style: .default) { [weak self, weak alert] _ in
        guard let self,
          let x = Double(alert?.textFields?[0].text ?? ""),
          let y = Double(alert?.textFields?[1].text ?? ""),
          self.exec(["action": "set_point", "index": idx, "x": x, "y": y]) != nil
        else { return }
        self.updateMenu(); self.plot.refresh()
      })
      present(alert, animated: true)
    }

    private func promptAnalysisEdit(_ idx: Int, isTangent: Bool) {
      let alert = UIAlertController(title: isTangent ? "修改切点 x" : "修改积分上下限", message: nil, preferredStyle: .alert)
      alert.addTextField { $0.placeholder = isTangent ? "x" : "下限"; $0.keyboardType = .numbersAndPunctuation }
      if !isTangent {
        alert.addTextField { $0.placeholder = "上限"; $0.keyboardType = .numbersAndPunctuation }
      }
      alert.addAction(UIAlertAction(title: "取消", style: .cancel))
      alert.addAction(UIAlertAction(title: "应用", style: .default) { [weak self, weak alert] _ in
        guard let self, let a = Double(alert?.textFields?[0].text ?? "") else { return }
        let b = isTangent ? 0 : (Double(alert?.textFields?[1].text ?? "") ?? 0)
        if self.exec(["action": "set_analysis", "index": idx, "a": a, "b": b]) != nil {
          self.updateMenu(); self.plot.refresh()
        }
      })
      present(alert, animated: true)
    }

    private func promptRename(_ key: String, current: String) {
      let alert = UIAlertController(title: "重命名", message: nil, preferredStyle: .alert)
      alert.addTextField { $0.text = current; $0.placeholder = "新名称" }
      alert.addAction(UIAlertAction(title: "取消", style: .cancel))
      alert.addAction(UIAlertAction(title: "确定", style: .default) { [weak self, weak alert] _ in
        guard let self, let name = alert?.textFields?.first?.text,
          self.exec(["action": "rename", "key": key, "name": name]) != nil
        else { return }
        self.updateMenu(); self.plot.refresh()
      })
      present(alert, animated: true)
    }

    // MARK: - Algebra TableView & Value Table
    func numberOfSections(in tableView: UITableView) -> Int {
      tableView === objects ? algebraSections.count : 1
    }

    func tableView(_ tableView: UITableView, heightForHeaderInSection section: Int) -> CGFloat {
      tableView === objects ? 40 : 0
    }

    func tableView(_ tableView: UITableView, viewForHeaderInSection section: Int) -> UIView? {
      guard tableView === objects else { return nil }
      let sketch = section == 1
      let active = sketch == (drawLayer == "construction")
      let color = active ? accent : ink2
      let icon = UIImageView(image: UIImage(systemName: sketch ? "pencil.and.outline" : "square.on.square",
        withConfiguration: UIImage.SymbolConfiguration(pointSize: 14, weight: .medium)))
      icon.tintColor = color
      icon.contentMode = .center
      icon.widthAnchor.constraint(equalToConstant: 20).isActive = true
      let title = UILabel()
      title.text = sketch ? "草图构造层" : "正式图元层"
      title.font = .systemFont(ofSize: 13, weight: .semibold)
      title.textColor = color
      let note = UILabel()
      note.text = sketch ? "（隐藏不断算）" : nil
      note.font = .systemFont(ofSize: 11.5)
      note.textColor = ink3
      let count = UILabel()
      count.text = String(algebraSections[section].count)
      count.font = .monospacedDigitSystemFont(ofSize: 12, weight: .medium)
      count.textColor = ink3
      let row = UIStackView(arrangedSubviews: [icon, title, note, UIView(), count])
      row.alignment = .center
      row.spacing = 6
      row.setCustomSpacing(0, after: title)
      row.isLayoutMarginsRelativeArrangement = true
      row.directionalLayoutMargins = .init(top: 0, leading: 13, bottom: 0, trailing: 16)
      row.backgroundColor = active ? accent.withAlphaComponent(0.065) : ink.withAlphaComponent(0.035)
      row.isAccessibilityElement = true
      row.accessibilityTraits = .header
      row.accessibilityLabel = [title.text, note.text, "\(algebraSections[section].count) 个图元",
        active ? "当前绘制层" : nil].compactMap { $0 }.joined(separator: "，")
      return row
    }

    func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
      if tableView === vtTable { return vtRows.count }
      return algebraSections[section].count
    }

    func tableView(_ tableView: UITableView, heightForRowAt path: IndexPath) -> CGFloat {
      if tableView === vtTable { return 26 }
      let i = algebraSections[path.section][path.row]
      if i >= curvesState.count {
        let j = i - curvesState.count
        if nodesState.indices.contains(j), let eq = nodesState[j]["equation"] as? String, !eq.isEmpty {
          return 52
        }
      }
      return 44
    }

    func tableView(_ tableView: UITableView, cellForRowAt path: IndexPath) -> UITableViewCell {
      if tableView === vtTable {
        let cell = tableView.dequeueReusableCell(withIdentifier: "vt")
          ?? UITableViewCell(style: .value1, reuseIdentifier: "vt")
        let row = vtRows[path.row]
        cell.textLabel?.font = .monospacedDigitSystemFont(ofSize: 11.5, weight: .regular)
        cell.detailTextLabel?.font = .monospacedDigitSystemFont(ofSize: 11.5, weight: .regular)
        if let x = row[0] as? Double { cell.textLabel?.text = String(format: "%.5g", x) }
        else { cell.textLabel?.text = "—" }
        if let y = row[1] as? Double { cell.detailTextLabel?.text = String(format: "%.5g", y) }
        else { cell.detailTextLabel?.text = "未定义" }
        return cell
      }
      let cell = tableView.dequeueReusableCell(withIdentifier: AlgebraRowCell.reuseID, for: path) as! AlgebraRowCell
      let i = algebraSections[path.section][path.row]
      let isCurve = i < curvesState.count
      let key = isCurve ? "f\(i)" : "n\(i - curvesState.count)"
      let item = isCurve ? curvesState[i] : nodesState[i - curvesState.count]
      let colorHex = item["color"] as? String ?? "#2563eb"
      let hidden = item["hidden"] as? Bool ?? false
      let color = MathSVGIcon.colorFromHex(colorHex)

      cell.backgroundColor = (selectedKey == key) ? accentSoft : .clear
      cell.gutterLine.isHidden = true
      cell.kebabButton.isHidden = (selectedKey != key)
      cell.eqLabel.textColor = ink3
      cell.kebabButton.tintColor = ink2
      cell.dotButton.setImage(MathSVGIcon.dot(color: color, filled: !hidden, size: 13.5), for: .normal)
      cell.dotButton.accessibilityLabel = hidden ? "显示 \(key)" : "隐藏 \(key)"
      cell.onToggleVisibility = { [weak self] in
        guard let self, self.exec(["action": "style", "key": key, "hidden": !hidden]) != nil else { return }
        self.updateMenu()
        self.plot.refresh()
      }

      if isCurve {
        let raw = item["raw"] as? String ?? ""
        let isConstr = (item["layer"] as? String) == "construction"
        cell.titleLabel.text = raw.replacingOccurrences(of: "^2", with: "²").replacingOccurrences(of: "^3", with: "³").replacingOccurrences(of: "*", with: "·")
        cell.titleLabel.accessibilityLabel = raw
        cell.titleLabel.font = UIFont(name: "Georgia-Italic", size: 15.5) ?? .italicSystemFont(ofSize: 15.5)
        cell.titleLabel.textColor = (hidden || isConstr) ? ink3 : ink
        let symD = item["symbolicDerivative"] as? String ?? ""
        var subParts: [String] = []
        if !symD.isEmpty && exactLabels { subParts.append("f′ = \(symD)") }
        if exactLabels, let second = item["symbolicDerivative2"] as? String, !second.isEmpty {
          subParts.append("f″ = \(second)")
        }
        let sub = subParts.joined(separator: " · ")
        cell.eqLabel.text = sub
        cell.eqLabel.isHidden = sub.isEmpty
      } else {
        let disp = item["display"] as? String ?? ""
        let eq = item["equation"] as? String ?? ""
        let isConstr = (item["layer"] as? String) == "construction"
        let refCount = item["formalRefCount"] as? Int ?? 0
        let exactPt = item["exactPoint"] as? String ?? ""
        let exactM = item["exactMetric"] as? String ?? ""
        cell.titleLabel.text = disp
        cell.titleLabel.accessibilityLabel = disp
        cell.titleLabel.font = .systemFont(ofSize: 13.5, weight: .regular)
        cell.titleLabel.textColor = (hidden || isConstr) ? ink3 : ink
        let subAttr = NSMutableAttributedString()
        if !eq.isEmpty {
          subAttr.append(NSAttributedString(string: eq + "  ", attributes: [.foregroundColor: ink2, .font: UIFont.monospacedDigitSystemFont(ofSize: 11, weight: .regular)]))
        }
        let exVal = !exactPt.isEmpty ? exactPt : exactM
        if exactLabels && !exVal.isEmpty {
          subAttr.append(NSAttributedString(string: " = \(exVal) ", attributes: [
            .foregroundColor: violetInk,
            .backgroundColor: violetSoft,
            .font: UIFont.monospacedDigitSystemFont(ofSize: 10.5, weight: .semibold),
          ]))
        }
        if isConstr && refCount > 0 {
          let badge = "引用 \(refCount)"
          subAttr.append(NSAttributedString(string: badge, attributes: [.foregroundColor: ink3, .font: UIFont.systemFont(ofSize: 10.5, weight: .semibold)]))
        }
        cell.eqLabel.attributedText = subAttr
        cell.eqLabel.isHidden = (subAttr.length == 0)
      }

      cell.kebabButton.accessibilityLabel = isCurve ? "函数选项 \(i + 1)" : "对象选项 \(i - curvesState.count + 1)"
      var menuItems: [UIMenuElement] = []
      if isCurve {
        let raw = item["raw"] as? String ?? ""
        let ck = item["kind"] as? Int ?? 0
        menuItems.append(UIAction(title: "编辑表达式") { [weak self] _ in
          self?.slot = Int32(i)
          self?.selector.setTitle("f\(i + 1)", for: .normal)
          self?.input.text = raw
          self?.input.becomeFirstResponder()
        })
        if ck == 0 {
          menuItems.append(UIAction(title: "函数值表") { [weak self] _ in
            self?.openValueTable(curveIndex: i, colorHex: colorHex)
          })
          menuItems.append(UIMenu(
            title: "微积分分析",
            children: ["零点", "极值点", "切线", "定积分", "查看结果", "绘制导函数"].enumerated().map { j, title in
              UIAction(title: title) { [weak self] _ in
                guard let self else { return }
                if j == 5 { self.changed(self.session.apply(35, slot: Int32(i))) }
                else { self.analyze(Int32(i), UInt32(j + 20), title) }
              }
            }))
        }
      } else {
        let j = i - curvesState.count
        if item["canToggleEq"] as? Bool == true {
          let form = item["eqForm"] as? Int ?? 0
          menuItems.append(UIAction(title: form == 0 ? "切换为一般/斜截式" : "切换为标准式") { [weak self] _ in
            guard let self, self.exec(["action": "toggle_eq_form", "index": j]) != nil else { return }
            self.updateMenu()
          })
        }
        if item["type"] as? String == "point" {
          menuItems.append(UIAction(title: "修改坐标") { [weak self] _ in self?.promptPointCoords(j) })
        }
      }
      menuItems.append(UIAction(title: "重命名") { [weak self] _ in
        self?.promptRename(key, current: item["name"] as? String ?? "")
      })
      menuItems.append(UIAction(title: hidden ? "在画布显示" : "在画布隐藏") { [weak self] _ in
        guard let self, self.exec(["action": "style", "key": key, "hidden": !hidden]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
      })
      menuItems.append(UIMenu(
        title: "标签模式",
        children: [(0, "隐藏"), (1, "仅名称"), (2, "仅数值"), (3, "名称与数值")].map { m, lbl in
          UIAction(title: lbl) { [weak self] _ in
            guard let self, self.exec(["action": "label_mode", "key": key, "mode": m]) != nil else { return }
            self.updateMenu(); self.plot.refresh()
          }
        }))
      menuItems.append(UIMenu(
        title: "颜色与线宽",
        children: [("蓝色", "#2563eb"), ("红色", "#dc2626"), ("绿色", "#059669"), ("紫色", "#7c3aed")].map { name, hex in
          UIMenu(title: name, children: [1, 2, 4, 6].map { w in
            UIAction(title: "线宽 \(w)") { [weak self] _ in
              guard let self, self.exec(["action": "style", "key": key, "color": hex, "width": w]) != nil else { return }
              self.updateMenu(); self.plot.refresh()
            }
          })
        }))
      let objLayer = item["layer"] as? String ?? "formal"
      menuItems.append(UIAction(
        title: objLayer == "construction" ? "晋升到正式层" : "移至草图构造层",
        image: UIImage(systemName: objLayer == "construction" ? "arrow.up.square" : "square.dashed")
      ) { [weak self] _ in
        let next = objLayer == "construction" ? "formal" : "construction"
        guard let self, self.exec(["action": "set_object_layer", "key": key, "layer": next]) != nil else { return }
        self.updateMenu(); self.plot.refresh()
      })
      menuItems.append(UIAction(title: "删除", image: UIImage(systemName: "trash"), attributes: .destructive) { [weak self] _ in
        self?.deleteWithGuard(key)
      })
      cell.kebabButton.menu = UIMenu(children: menuItems)

      // UI v2: Algebra row birth-beat badge (click to shift beat or toggle 仅本镜!)
      if directorMode != "off" && !directorBeats.isEmpty {
        let born = item["bornBeat"] as? Int ?? -1
        let isOnly = item["onlyCurrentBeat"] as? Bool ?? false
        let isConstr = (item["layer"] as? String) == "construction"
        let refCount = item["formalRefCount"] as? Int ?? 0
        var bCfg = cell.beatBadge.configuration ?? UIButton.Configuration.plain()
        bCfg.contentInsets = NSDirectionalEdgeInsets(top: 2.5, leading: 6, bottom: 2.5, trailing: 6)
        bCfg.background.cornerRadius = 6
        bCfg.image = UIImage(systemName: "film", withConfiguration: UIImage.SymbolConfiguration(pointSize: 10, weight: .medium))
        bCfg.imagePadding = 3
        bCfg.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
          var o = $0; o.font = .systemFont(ofSize: 10, weight: .semibold); return o
        }
        if isOnly {
          let amber = isDarkTheme ? UIColor(red: 0.98, green: 0.75, blue: 0.14, alpha: 1) : UIColor(red: 0.71, green: 0.33, blue: 0.04, alpha: 1)
          bCfg.title = "仅 \(directorBeat + 1)"
          cell.beatBadge.accessibilityLabel = "仅第 \(directorBeat + 1) 镜"
          bCfg.baseForegroundColor = amber
          bCfg.background.backgroundColor = amber.withAlphaComponent(0.16)
        } else if isConstr && refCount > 0 {
          bCfg.title = born >= 0 ? "继承 \(born + 1)" : "继承"
          cell.beatBadge.accessibilityLabel = born >= 0 ? "继承第 \(born + 1) 镜" : "继承分镜"
          bCfg.baseForegroundColor = accent
          bCfg.background.backgroundColor = accentSoft
        } else if born >= 0 {
          bCfg.title = String(born + 1)
          cell.beatBadge.accessibilityLabel = "第 \(born + 1) 镜"
          bCfg.baseForegroundColor = ink2
          bCfg.background.backgroundColor = subtleBg
        } else {
          bCfg.title = "+"
          cell.beatBadge.accessibilityLabel = "添加到分镜"
          bCfg.baseForegroundColor = ink3
          bCfg.background.backgroundColor = subtleBg
        }
        cell.beatBadge.configuration = bCfg
        var shiftActions: [UIAction] = directorBeats.enumerated().map { bIdx, bt in
          let nm = bt["title"] as? String ?? "第 \(bIdx + 1) 步"
          return UIAction(title: "移至 \(bIdx + 1)/\(directorBeats.count) · \(nm)", state: born == bIdx ? .on : .off) { [weak self] _ in
            guard let self, self.exec(["action": "director_shift_item_beat", "key": key, "targetBeat": bIdx]) != nil else { return }
            self.updateMenu(); self.plot.refresh()
          }
        }
        shiftActions.append(UIAction(title: isOnly ? "取消仅本镜显示" : "仅本镜显示（下镜退场）", state: isOnly ? .on : .off) { [weak self] _ in
          guard let self, self.exec(["action": "director_toggle_only_current", "key": key]) != nil else { return }
          self.updateMenu(); self.plot.refresh()
        })
        cell.beatBadge.menu = UIMenu(children: shiftActions)
        cell.beatBadge.isHidden = false
      } else {
        cell.beatBadge.isHidden = true
      }
      return cell
    }

    func tableView(_ tableView: UITableView, didSelectRowAt path: IndexPath) {
      if tableView === vtTable { return }
      tableView.deselectRow(at: path, animated: true)
      let i = algebraSections[path.section][path.row]
      if narrow { view.endEditing(true); collapsed = true }
      if i < curvesState.count {
        let key = "f\(i)"
        _ = exec(["action": "select", "key": key])
        selectedKey = key
        slot = Int32(i)
        selector.setTitle("f\(i + 1)", for: .normal)
        input.text = curvesState[i]["raw"] as? String
        if let footer = objects.tableFooterView { objects.scrollRectToVisible(footer.frame, animated: false) }
        updateMenu()
        plot.refresh()
        if !narrow { input.becomeFirstResponder() }
      } else {
        let j = i - curvesState.count
        let key = "n\(j)"
        _ = exec(["action": "select", "key": key])
        selectedKey = key
        updateMenu()
        plot.refresh()
      }
    }

    // MARK: - Command Catalog Autocomplete (command_catalog_json)
    private func loadCommandCatalog() {
      guard let res = session.exec(["action": "command_catalog"]),
        let raw = res["catalog"] as? String,
        let data = raw.data(using: .utf8),
        let arr = (try? JSONSerialization.jsonObject(with: data)) as? [[String: String]]
      else { return }
      commandCatalog = arr
    }

    private func updateCommandSuggestions() {
      let query = (input.text ?? "").trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
      guard !commandCatalog.isEmpty else {
        cmdSuggestScroll.isHidden = true
        return
      }
      let favorites = ["Tangent", "Integral", "Derivative"].compactMap { name in
        commandCatalog.first { $0["name"] == name }
      }
      let filtered = commandCatalog.filter { item in
        let name = (item["name"] ?? "").lowercased()
        let zh = (item["zh"] ?? "").lowercased()
        let sig = (item["sig"] ?? "").lowercased()
        return name.contains(query) || zh.contains(query) || sig.contains(query)
      }.prefix(8)
      cmdSuggestStack.arrangedSubviews.forEach { $0.removeFromSuperview() }
      let matches = query.isEmpty || filtered.isEmpty ? favorites : Array(filtered)
      cmdSuggestScroll.contentOffset = .zero
      for item in matches {
        let sig = item["sig"] ?? item["name"] ?? ""
        let zh = item["zh"] ?? ""
        var cfg = UIButton.Configuration.tinted()
        cfg.title = zh.isEmpty ? sig : "\(zh) · \(sig)"
        cfg.baseForegroundColor = SFDesignTokens.brandText
        cfg.cornerStyle = .capsule
        cfg.contentInsets = NSDirectionalEdgeInsets(top: 3, leading: 10, bottom: 3, trailing: 10)
        cfg.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
          var o = $0; o.font = .systemFont(ofSize: 11.5, weight: .medium); return o
        }
        let b = SFDesignTokens.button(configuration: cfg, primaryAction: UIAction { [weak self] _ in
          guard let self else { return }
          self.slot = -1
          self.selector.setTitle("＋", for: .normal)
          self.input.text = sig
          self.updateCommandSuggestions()
          self.input.becomeFirstResponder()
        })
        cmdSuggestStack.addArrangedSubview(b)
      }
      cmdSuggestScroll.isHidden = false
    }

    // MARK: - Formula Submit & Analysis
    @objc private func clearSelectionIfEmpty() {
      if input.text?.isEmpty == true {
        input.placeholder = slot < 0 ? "输入公式或指令…" : "修改函数"
      }
      updateCommandSuggestions()
    }

    func textFieldShouldReturn(_ textField: UITextField) -> Bool {
      if textField === expression { submitExpression(); return true }
      if textField === noteField || textField === amountField {
        textField.resignFirstResponder()
        return true
      }
      submit()
      return true
    }

    @objc private func submit() {
      pause()
      guard input.markedTextRange == nil, let text = input.text?.trimmingCharacters(in: .whitespaces), !text.isEmpty else {
        return
      }
      input.resignFirstResponder()
      if slot >= 0 {
        changed(session.apply(10, slot: slot, data: Data(text.utf8)))
      } else {
        let ok = exec(["action": "command", "text": text, "view": plot.viewBox()]) != nil
        if ok {
          changed(true)
        } else {
          resetDraft()
        }
      }
    }

    private func analyze(_ index: Int32, _ op: UInt32, _ title: String) {
      pause()
      view.endEditing(true)
      let result = sf_math_analysis(session.id, UInt32(index))
      defer { sf_bytes_free(result) }
      let message = result.ptr.map {
        String(decoding: UnsafeBufferPointer(start: $0, count: result.len), as: UTF8.self)
      }
      let prompt = UIAlertController(title: title, message: message ?? "暂无结果", preferredStyle: .alert)
      if op == 24 {
        prompt.addAction(UIAlertAction(title: "完成", style: .default))
      } else {
        let half = plot.bounds.width / (2 * plot.zoom)
        let values: [Double] =
          op == 22 ? [1] : op == 23 ? [0, 2] : [plot.centerWorld.x - half, plot.centerWorld.x + half]
        for (i, value) in values.enumerated() {
          prompt.addTextField { field in
            field.text = String(value)
            field.placeholder = op == 22 ? "切点横坐标" : i == 0 ? "起点" : "终点"
            field.accessibilityLabel = field.placeholder
            field.keyboardType = .numbersAndPunctuation
          }
        }
        prompt.addAction(UIAlertAction(title: "取消", style: .cancel))
        let revision = session.revision
        prompt.addAction(
          UIAlertAction(title: "构造", style: .default) { [weak self, weak prompt] _ in
            guard let self, let fields = prompt?.textFields, self.session.revision == revision else { return }
            let numbers = fields.compactMap { Double($0.text ?? "") }
            guard numbers.count == values.count,
              self.session.apply(op, CGPoint(x: numbers[0], y: numbers.last ?? 0), slot: index)
            else {
              self.setHint("未添加，请检查范围、定义域或重复构造")
              return
            }
            self.resetDraft()
            self.updateMenu()
            let bytes = sf_math_analysis(self.session.id, UInt32(index))
            defer { sf_bytes_free(bytes) }
            if let p = bytes.ptr {
              let text = String(decoding: UnsafeBufferPointer(start: p, count: bytes.len), as: UTF8.self)
              self.setHint(text.components(separatedBy: "\n").last ?? "")
            }
          })
      }
      present(prompt, animated: true)
    }

    private func changed(_ ok: Bool) {
      resetDraft()
      if !ok {
        setHint("未更改工程，请检查公式、对象或历史记录")
        return
      }
      slot = -1
      input.text = ""
      updateCommandSuggestions()
      selector.setTitle("＋", for: .normal)
      input.placeholder = "输入公式或指令…"
      updateMenu()
      plot.refresh()
    }

    @objc private func resetDraft() {
      plot.assist.clear()
      pencilPick = nil
      constructionPalette.dismiss()
      pause()
      cancelSlide()
      _ = plot.finishDrag(nil)
      picks.removeAll()
      penPoints.removeAll()
      _ = exec(["action": "clear_draft"])
      plot.preview = nil
      if let def = MathCatalog.toolByID[selectedTool] {
        setHint("\(def.title)  ·  \(def.help)")
      }
      plot.refresh()
    }

    @objc private func undoEdit() { constructionPalette.dismiss(); pause(); changed(session.apply(8)) }
    @objc private func redoEdit() { constructionPalette.dismiss(); pause(); changed(session.apply(9)) }

    private func fitAll() {
      resetDraft()
      let aspect = Double(max(1, plot.bounds.width) / max(1, plot.bounds.height))
      if let res = exec(["action": "fit_all", "view": plot.viewBox(), "aspect": aspect]),
        let box = res["box"] as? [Double], box.count == 4
      {
        plot.centerWorld = CGPoint(x: (box[0] + box[2]) / 2, y: (box[1] + box[3]) / 2)
        plot.zoom = max(1, min(1e6, min(plot.bounds.width / (box[2] - box[0]), plot.bounds.height / (box[1] - box[3]))))
        plot.refresh()
      }
    }

    #if DEBUG
    func applyDebugM11(exact: Bool, dualView: Bool, derivOrder: Int = 1) {
      if exec(["action": "set_m11_options", "exactLabels": exact, "dualView": dualView, "derivOrder": derivOrder]) != nil {
        if isViewLoaded { updateMenu(); plot.refresh() }
      }
    }
    func startDebugDirector() {
      if exec(["action": "director_auto_split"]) != nil {
        if isViewLoaded { updateMenu(); plot.refresh() }
      }
    }
    func setDebugDirectorMode(_ mode: String) {
      if exec(["action": "director_set_mode", "mode": mode]) != nil {
        if isViewLoaded { updateMenu(); plot.refresh() }
      }
    }
    func loadDebugSSOTDemo(beat: Int = 0) {
      if exec(["action": "load_ssot_demo"]) != nil {
        if beat > 0 {
          _ = exec(["action": "director_set", "enabled": true, "beat": beat])
        }
        if isViewLoaded { updateMenu(); plot.refresh() }
      }
    }
    func checkClassroom() {
      loadDebugSSOTDemo(beat:2)
      setDebugDirectorMode("author")
      view.layoutIfNeeded()
      precondition(dock.isHidden && !derivPanel.isHidden)
      toggleDrawer()
      view.layoutIfNeeded()
      if view.bounds.width < 1500 { precondition(!dock.isHidden && derivPanel.isHidden) }
      plotMetric("MP")
      scan.compare = "MP²"
      hud.refresh(fast:false)
      view.layoutIfNeeded()
      precondition(scan.open && !scan.isHidden)
      if view.bounds.width < 1500 { precondition(dock.isHidden) }
      scan.drive?(0.3,false)
      precondition(scan.sampleCount == 64 && scan.hasTwoTracks)
      scan.drive?(0.6,true)
      precondition(scan.sampleCount == 201 && scan.hasTwoTracks)
      guard let bytes = session.snapshot(),let files = LessonExport.render(bytes,size:plot.bounds.size,
        center:plot.centerWorld,zoom:plot.zoom,count:3) else { preconditionFailure("分镜导出失败") }
      precondition(files.count == 4 && CGPDFDocument(files[0] as CFURL)?.numberOfPages == 3)
      for file in files.dropFirst() {
        let svg = try? String(contentsOf:file,encoding:.utf8)
        precondition(svg?.contains("<path") == true && svg?.contains("<image") == false)
      }
      try? FileManager.default.removeItem(at:files[0].deletingLastPathComponent())
      NSLog("SampiMath classroom check passed")
    }

    func setDebugCornersCollapsed(_ collapsed: Bool) {
      self.collapsed = collapsed
      if isViewLoaded { view.setNeedsLayout() }
    }
    func showDebugToolsTab() {
      collapsed = false
      if isViewLoaded { selectTab(1) }
      else { activeTab = 1 }
    }
    func showDebugLayersTab() {
      collapsed = false
      if isViewLoaded { selectTab(2) }
      else { activeTab = 2 }
    }
    #endif

    // MARK: - Save / Reopen / Card Import / Export
    @objc private func save() {
      pause()
      guard let bytes = session.snapshot() else {
        setHint("工程超出限制")
        return
      }
      if useDebugSandboxFile {
        let path = url
        storage.async { [weak self] in
          let ok = (try? bytes.write(to: path, options: .atomic)) != nil
          DispatchQueue.main.async { [weak self] in
            self?.setHint(ok ? "已保存到 NativeMath-Debug.sfgraph" : "保存失败")
          }
        }
        return
      }
      let dir = FileManager.default.temporaryDirectory
        .appendingPathComponent("sampimath-export-\(UUID().uuidString)", isDirectory: true)
      let fileURL = dir.appendingPathComponent("SampiMath.sfgraph")
      storage.async { [weak self] in
        var ok = false
        do {
          try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
          try bytes.write(to: fileURL, options: .atomic)
          ok = true
        } catch {
          try? FileManager.default.removeItem(at: dir)
        }
        DispatchQueue.main.async { [weak self] in
          guard let self, ok, self.viewIfLoaded?.window != nil, self.presentedViewController == nil else {
            try? FileManager.default.removeItem(at: dir)
            self?.setHint("保存失败")
            return
          }
          if case .export(let oldDir) = self.activePickerMode {
            try? FileManager.default.removeItem(at: oldDir)
          }
          self.activePickerMode = .export(dir)
          let picker = UIDocumentPickerViewController(forExporting: [fileURL], asCopy: true)
          picker.delegate = self
          self.present(picker, animated: true)
        }
      }
    }

    @discardableResult
    func openCardModel(_ model: String) -> Bool {
      guard let data = GraphInput.decodeCard(model), replaceDocument(data)
      else {
        if isViewLoaded { setHint("无法读取卡片，当前内容已保留") }
        return false
      }
      return true
    }

    private func replaceDocument(_ bytes: Data) -> Bool {
      guard GraphInput.valid(bytes), clock == nil, !sliding, !plot.dragging,
        session.apply(11, data: bytes) else { return false }
      invalidateExport()
      scan.close()
      hud.resetTracking()
      closeExpression()
      pendingFit = true
      if isViewLoaded {
        changed(true)
        fitDocument()
      }
      return true
    }

    private func fitDocument() {
      guard pendingFit, plot.bounds.width > 1, plot.bounds.height > 1 else { return }
      var box = [Double](repeating: 0, count: 4)
      guard sf_math_view(session.id, &box) == 1 else { return }
      pendingFit = false
      plot.centerWorld = CGPoint(x: (box[0] + box[2]) / 2, y: (box[1] + box[3]) / 2)
      plot.zoom = max(1, min(1e6, min(plot.bounds.width / (box[2] - box[0]), plot.bounds.height / (box[1] - box[3]))))
      plot.refresh()
    }

    @objc private func reopen() {
      pause()
      if useDebugSandboxFile {
        let path = url
        let rev = session.revision
        let request = UUID()
        importID = request
        storage.async { [weak self] in
          let bytes = GraphInput.read(path)
          DispatchQueue.main.async { [weak self] in
            guard let self, self.importID == request, self.session.revision == rev,
              self.viewIfLoaded?.window != nil
            else { return }
            guard let bytes, self.replaceDocument(bytes) else {
              self.setHint("无法读取工程，当前内容已保留")
              return
            }
            self.onFileReplacement?()
          }
        }
        return
      }
      guard presentedViewController == nil else { return }
      let types: [UTType] = [UTType(filenameExtension: "sfgraph") ?? .json, .json, .data]
      let picker = UIDocumentPickerViewController(forOpeningContentTypes: types, asCopy: true)
      picker.allowsMultipleSelection = false
      picker.delegate = self
      activePickerMode = .open
      present(picker, animated: true)
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
      let mode = activePickerMode
      activePickerMode = nil
      guard let mode else { return }
      switch mode {
      case .export(let dir):
        try? FileManager.default.removeItem(at: dir)
        setHint("已保存 .sfgraph 工程")
      case .open:
        guard let url = urls.first else { return }
        let rev = session.revision
        let request = UUID()
        importID = request
        let fileName = url.lastPathComponent
        storage.async { [weak self] in
          let bytes = GraphInput.read(url)
          DispatchQueue.main.async { [weak self] in
            guard let self, self.importID == request, self.session.revision == rev,
              self.viewIfLoaded?.window != nil
            else { return }
            guard let bytes, self.replaceDocument(bytes)
            else {
              self.setHint("无法读取工程，当前内容已保留")
              return
            }
            self.onFileReplacement?()
            self.setHint("已打开：\(fileName)")
          }
        }
      }
    }

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
      if case .export(let dir) = activePickerMode {
        try? FileManager.default.removeItem(at: dir)
      }
      activePickerMode = nil
    }

    func beginExternalImport() -> () -> Bool {
      let request = UUID()
      importID = request
      let rev = session.revision
      return { [weak self] in self?.importID == request && self?.session.revision == rev }
    }

    @discardableResult
    func replaceDocumentFromExternal(_ bytes: Data) -> Bool {
      guard replaceDocument(bytes) else {
        if isViewLoaded { setHint("无法读取卡片，当前内容已保留") }
        return false
      }
      onFileReplacement?()
      return true
    }

    var currentHintText: String { hint.text ?? "" }

    func snapshotData() -> Data? { session.snapshot() }

    @discardableResult
    func applyCommand(_ text: String) -> Bool {
      let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
      guard !trimmed.isEmpty else { return false }
      let ok = exec(["action": "command", "text": trimmed]) != nil
      changed(ok)
      return ok
    }

    func evalCommands(_ commands: String) {
      let lines = commands
        .split(whereSeparator: { $0 == "\n" || $0 == ";" })
        .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
        .filter { !$0.isEmpty }
      var anyOK = false
      for line in lines where exec(["action": "command", "text": line]) != nil {
        anyOK = true
      }
      if anyOK {
        resetDraft()
        updateMenu()
        plot.refresh()
      }
    }

    func triggerCardExport(update: Bool, completion: ((String) -> Void)? = nil) {
      exportPlotImpl(update, completion: completion)
    }

    private func exportPlot(_ update: Bool?) {
      exportPlotImpl(update, completion: nil)
    }

    private func exportPlotImpl(_ update: Bool?, completion: ((String) -> Void)?) {
      resetDraft()
      invalidateExport()
      let writer = update.flatMap { prepareCard?($0) }
      guard update == nil || writer != nil else {
        let msg = "原卡片或笔记不可用"
        setHint(msg)
        completion?(msg)
        return
      }
      guard let bytes = session.snapshot() else {
        let msg = "工程超出限制"
        setHint(msg)
        completion?(msg)
        return
      }
      let id = exportID
      let rev = session.revision
      let handle = session.id
      let size = plot.bounds.size
      let center = plot.centerWorld
      let zoom = plot.zoom
      let deadline = DispatchTime.now() + 15
      setHint("正在生成预览")
      storage.async { [weak self] in
        let payload = autoreleasepool {
          MathCardPayload.make(bytes, size: size, center: center, zoom: zoom)
        }
        DispatchQueue.main.async { [weak self] in
          guard let self, self.exportID == id, self.viewIfLoaded?.window != nil else {
            completion?("导出已取消")
            return
          }
          guard self.session.id == handle, self.session.revision == rev,
            self.plot.bounds.size == size, self.plot.centerWorld == center, self.plot.zoom == zoom,
            self.clock == nil, !self.sliding, !self.plot.dragging, DispatchTime.now() < deadline
          else {
            let msg = "画板已变化或导出超时，请重试"
            self.setHint(msg)
            completion?(msg)
            return
          }
          guard let payload else {
            let msg = "预览生成失败"
            self.setHint(msg)
            completion?(msg)
            return
          }
          if let writer {
            writer(payload) { [weak self] message in
              guard let self, self.exportID == id else {
                completion?("导出已取消")
                return
              }
              self.setHint(message)
              completion?(message)
            }
          } else {
            self.share(payload)
            completion?("已生成工程、PNG 和 PDF")
          }
        }
      }
    }

    private func exportTikz() {
      guard let res = exec(["action": "export_tikz", "zoom": plot.zoom, "view": plot.viewBox()]),
        let tikz = res["tikz"] as? String
      else { return }
      let url = FileManager.default.temporaryDirectory.appendingPathComponent("SampiMath.tex")
      do {
        try Data(tikz.utf8).write(to: url, options: .atomic)
        let sheet = UIActivityViewController(activityItems: [url], applicationActivities: nil)
        sheet.popoverPresentationController?.sourceView = brandLogoBtn
        sheet.popoverPresentationController?.sourceRect = brandLogoBtn.bounds
        present(sheet, animated: true)
        setHint("已导出 TikZ (.tex)")
      } catch {
        setHint("无法写入 TikZ 文件")
      }
    }

    private func share(_ payload: MathCardPayload) {
      let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
      let urls = ["sfgraph", "png", "pdf"].map { dir.appendingPathComponent("SampiMath." + $0) }
      do {
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        for (data, url) in zip([payload.graph, payload.png, payload.pdf], urls) {
          try data.write(to: url, options: .atomic)
        }
      } catch {
        try? FileManager.default.removeItem(at: dir)
        setHint("无法写入导出文件")
        return
      }
      let sheet = UIActivityViewController(activityItems: urls, applicationActivities: nil)
      sheet.popoverPresentationController?.sourceView = brandLogoBtn
      sheet.popoverPresentationController?.sourceRect = brandLogoBtn.bounds
      sheet.completionWithItemsHandler = { _, _, _, _ in
        try? FileManager.default.removeItem(at: dir)
      }
      setHint("已生成工程、PNG 和 PDF")
      present(sheet, animated: true)
    }

    // MARK: - Gestures (all 51 tools + hover + drag + select + attach + pen + pan/pinch)
    private func previewConstruction(_ tool: String?, _ indices: [Int]) {
      var paths: [[Double]] = []
      if let tool {
        let pair: [BoardFields] = indices.map { ["kind": "node", "index": $0] }
        let result = session.exec(["action": "preview_tool", "tool": tool,
          "picks": pair, "view": plot.viewBox(), "radius": 9 / plot.zoom])
        paths = result?["paths"] as? [[Double]] ?? []
        if tool == "reflect", let id = indices.first, nodesState.indices.contains(id),
          let x = nodesState[id]["x"] as? Double, let y = nodesState[id]["y"] as? Double,
          let q = paths.first, q.count == 3 {
          paths.append([1,x,y,q[1],q[2]])
        }
      }
      plot.assist.preview(paths, plot: plot)
    }

    private func probePencil(_ p: CGPoint) -> BoardFields {
      var mode = "density"
      if selectedTool == "point" { mode = "point" }
      else if selectedTool == "intersection" && picks.isEmpty { mode = "intersection" }
      else if ["move","select"].contains(selectedTool) { mode = "existing" }
      else if let def = MathCatalog.toolByID[selectedTool],
        def.isMulti || def.pattern.dropFirst(picks.count).first == "p" { mode = "point" }
      var request: BoardFields = ["action":"hover","x":p.x,"y":p.y,
        "radius":14/plot.zoom,"mode":mode]
      if let last = picks.last {
        request["source"] = last["index"]
        request["sx"] = last["x"]
        request["sy"] = last["y"]
      } else if let key = selectedKey, let item = nodesState.first(where: { $0["id"] as? String == key }),
        item["isPoint"] as? Bool == true {
        request["source"] = item["index"]
      }
      var result = session.exec(request) ?? [:]
      if mode == "density" { result["target"] = nil }
      return result
    }

    @objc private func pencilHover(_ g: UIHoverGestureRecognizer) {
      guard pencilPress == nil else { return }
      guard (g.state == .began || g.state == .changed), !plot.dragging,
        !presentingBeat, editor.isHidden else {
        pencilHoverLocation = nil
        shiftBadge.isHidden = true
        plot.assist.clear(keepPick: g.state == .ended || g.state == .cancelled)
        plot.preview = nil
        if !picks.isEmpty { pushDraft(cursor: nil) }
        readingPill.isHidden = true
        plot.refresh()
        return
      }
      let loc = g.location(in: plot)
      let p = plot.world(loc)
      pencilHoverLocation = loc
      if updateHoverLock(loc) { return }
      let result = probePencil(p)
      plot.assist.track(loc, result: result, plot: plot)
      let target = result["target"] as? BoardFields
      if target == nil { showReading(g,point:p) } else { readingPill.isHidden = true }
      let q = CGPoint(x:target?["x"] as? Double ?? p.x, y:target?["y"] as? Double ?? p.y)
      plot.radius = 9
      plot.preview = target == nil ? p : nil
      if !picks.isEmpty { pushDraft(cursor:q) }
      plot.refresh()
    }

    @objc private func hover(_ g: UIHoverGestureRecognizer) {
      plot.radius = 9
      let p = plot.world(g.location(in: plot))
      showReading(g, point:p)
      plot.preview = g.state == .changed ? p : nil
      if !picks.isEmpty && g.state == .changed {
        pushDraft(cursor: p)
      }
      plot.refresh()
    }

    // A stationary blank finger may precede the Pencil. Defer its tap until lift
    // so it never inserts a stray vertex or cancels the Pencil's transaction.
    @objc private func routePress(_ g: PlotPress) {
      let loc = g.location(in: plot)
      let ended = g.state == .ended || g.state == .cancelled || g.state == .failed
      if g.pencil {
        guard !fingerDrawing else { return }
        if g.state == .began {
          pencilPress = g
          pencilHoverLocation = nil
          thumbConsumed = pendingThumb != nil
          thumbDown = thumbConsumed
        }
        guard pencilPress === g else { return }
        interact(g, phase: g.state, loc: loc)
        if ended {
          pencilPress = nil
          thumbDown = false
          shiftBadge.isHidden = true
          plot.assist.clear()
        }
        return
      }
      if g.state == .began {
        let direct = g.allowedTouchTypes.first?.intValue == UITouch.TouchType.direct.rawValue
        let candidate = direct && editor.isHidden && !presentingBeat && attachingNode == nil
          && (loc.x <= 44 || hitTest(filter: "any", at: plot.world(loc), radius: 12 / plot.zoom) == nil)
        if candidate || pencilPress != nil {
          pendingThumb = candidate ? loc : nil
          thumbConsumed = pencilPress != nil
          if candidate, let pen = pencilPress {
            thumbDown = true
            interact(pen, phase: .changed, loc: pen.location(in: plot))
          } else if candidate, let tip = pencilHoverLocation { updateHoverLock(tip) }
          return
        }
        fingerDrawing = true
      }
      defer {
        if ended {
          fingerDrawing = false
          pendingThumb = nil
          thumbConsumed = false
          thumbDown = false
        }
      }
      if ended && pendingThumb != nil && pencilHoverLocation != nil {
        shiftBadge.isHidden = true
        plot.assist.clear()
        plot.preview = pencilHoverLocation.map { plot.world($0) }
        if !picks.isEmpty { pushDraft(cursor: plot.preview) }
        plot.refresh()
        return
      }
      if thumbConsumed {
        if ended && thumbDown {
          thumbDown = false
          shiftBadge.isHidden = true
          plot.assist.clear()
          if let pen = pencilPress { interact(pen, phase: .changed, loc: pen.location(in: plot)) }
        }
        return
      }
      if let start = pendingThumb {
        if ended { shiftBadge.isHidden = true }
        if g.state == .cancelled || g.state == .failed { return }
        if g.state == .changed && (pencilHoverLocation != nil || hypot(loc.x-start.x,loc.y-start.y) < 7) { return }
        pendingThumb = nil
        fingerDrawing = true
        interact(g, phase: .began, loc: start)
      }
      if fingerDrawing { interact(g, phase: g.state, loc: loc) }
    }

    private func showShift(_ text: String, at loc: CGPoint) {
      shiftBadge.text = "⇧  " + text
      let width = ceil(shiftBadge.intrinsicContentSize.width) + 24
      let pt = plot.convert(loc, to: stage.micro)
      shiftBadge.frame = CGRect(x: max(6, min(stage.micro.bounds.width-width-6, pt.x-width/2)),
        y: pt.y > 78 ? pt.y-68 : pt.y+38, width: width, height: 28)
      stage.micro.bringSubviewToFront(shiftBadge)
      shiftBadge.isHidden = false
    }

    private func lastAnchor() -> CGPoint? {
      if let cachedAnchor { return cachedAnchor }
      guard var pick = picks.last else { return nil }
      if pick["kind"] as? String == "world" {
        pick["action"] = "anchor"
        pick["radius"] = plot.radius / plot.zoom
        pick = session.exec(pick) ?? pick
      }
      if let idx = pick["index"] as? Int, nodesState.indices.contains(idx) { pick = nodesState[idx] }
      guard let x = pick["x"] as? Double, let y = pick["y"] as? Double else { return nil }
      cachedAnchor = CGPoint(x:x,y:y)
      return cachedAnchor
    }

    private func lockPoint(_ p: CGPoint, at loc: CGPoint) -> CGPoint? {
      guard attachingNode == nil, !presentingBeat else { return nil }
      if plot.dragging {
        if circleDriver { showShift("圆周 15°", at:loc); return p }
        guard draggingFreePoint else { return nil }
        if canScalePolygon { showShift("等比缩放", at: loc); return p }
      } else if selectedTool == "pen" {
        guard let start = penPoints.first else { return nil }
        return anglePoint(p, from: CGPoint(x:start[0],y:start[1]), at:loc)
      } else {
        guard selectedTool == "point" || ["segment","ray","line","arrow","polygon","many","chain"].contains(selectedTool)
          else { return nil }
        if let origin = lastAnchor() { return anglePoint(p, from:origin, at:loc) }
      }
      let q = CGPoint(x:p.x.rounded(),y:p.y.rounded())
      showShift(String(format:"整数 (%.0f, %.0f)", Double(q.x), Double(q.y)), at:loc)
      return q
    }

    private func anglePoint(_ p: CGPoint, from a: CGPoint, at loc: CGPoint) -> CGPoint {
      let dx = p.x-a.x, dy = p.y-a.y
      let step = CGFloat.pi/12
      let n = (atan2(dy,dx)/step).rounded()
      let length = hypot(dx,dy)
      showShift("\((Int(n)*15+360)%360)°", at:loc)
      return CGPoint(x:a.x+length*cos(n*step), y:a.y+length*sin(n*step))
    }

    @discardableResult private func updateHoverLock(_ loc: CGPoint) -> Bool {
      guard pendingThumb != nil, let q = lockPoint(plot.world(loc), at:loc) else { return false }
      plot.assist.clear()
      readingPill.isHidden = true
      plot.preview = nil
      plot.assist.markLockedPoint(q, plot:plot)
      if !picks.isEmpty { pushDraft(cursor:q) }
      plot.refresh()
      return true
    }

    private func interact(_ g: PlotPress, phase: UIGestureRecognizer.State, loc: CGPoint) {
      guard !overlaysHidden || presentingBeat || ["move", "select"].contains(selectedTool) else { return }
      pause()
      if ignoringPress && phase != .began {
        if phase != .changed { ignoringPress = false }
        return
      }
      ignoringPress = false
      if phase == .began {
        pencilPick = g.pencil ? plot.assist.take(loc, revision: session.revision) : nil
        plot.assist.clear()
      } else if hypot(loc.x-dragStartScreen.x,loc.y-dragStartScreen.y) > 10 {
        pencilPick = nil
      }
      defer { if phase == .ended || phase == .cancelled { pencilPick = nil } }
      var p = plot.world(loc)
      let locked = shiftHeld && phase != .cancelled && !(phase == .began && selectedTool == "point")
        ? lockPoint(p, at:loc) : nil
      if let locked {
        p = locked
        pencilPick = ["kind":"exact","x":Double(p.x),"y":Double(p.y)]
      } else if pencilPick?["kind"] as? String == "exact" || shiftHeld {
        pencilPick = nil
      }
      let mode: PlotSurface.DragMode = locked == nil ? .normal :
        (canScalePolygon ? .scale : circleDriver ? .circleStep : .normal)
      if let x = pencilPick?["x"] as? Double, let y = pencilPick?["y"] as? Double {
        p = CGPoint(x:x,y:y)
      }
      let radius = plot.radius / plot.zoom

      switch phase {
      case .began:
        constructionPalette.dismiss()
        stopReveal()
        if g.shift { addingMetric = true }
        readingPill.isHidden = true
        if !editor.isHidden {
          if let k = hitTest(filter:"any",at:p,radius:radius)?["key"] as? String,
             let token = hud.token(k) { expression.insertText(token); checkExpression() }
          else { closeExpression() }
          ignoringPress = true
          return
        }
        if presentingBeat && !g.pencil && (loc.x < 48 || loc.x > plot.bounds.width - 48) {
          ignoringPress = true
          step(loc.x < 48 ? -1 : 1)
          return
        }
        dragStartScreen = loc
        dragMoved = false
        draggingFreePoint = false
        canScalePolygon = false
        circleDriver = false
        plot.radius = g.pencil ? 9 : 16
        if presentingBeat {
          plot.dragging = session.apply(16,p,radius:plot.radius/plot.zoom)
        } else if selectedTool == "pen" {
          penPoints = [[p.x, p.y]]
          pushDraft(cursor: nil)
        } else if selectedTool == "point" && pencilPick != nil {
          plot.preview = nil
        } else if ["move", "select", "point"].contains(selectedTool) && attachingNode == nil {
          plot.preview = nil
          if let hit = hitTest(filter: "p", at: p, radius: plot.radius / plot.zoom),
            let idx = (hit["index"] as? NSNumber)?.intValue,
            nodesState.indices.contains(idx) {
            draggingFreePoint = nodesState[idx]["type"] as? String == "point"
            circleDriver = nodesState[idx]["isDriver"] as? Bool == true
          }
          plot.dragging = session.apply(16, p, radius: plot.radius / plot.zoom)
          if g.pencil && plot.dragging && draggingFreePoint, let key = selectedKey,
            let shape = nodesState.first(where: { $0["id"] as? String == key }),
            shape["isPoly"] as? Bool == true, let id = shape["index"] as? Int {
            canScalePolygon = session.apply(43, slot:Int32(id))
          }
          if shiftHeld && !plot.dragging && selectedTool == "point" {
            interact(g, phase:.changed, loc:loc)
          }
        } else {
          let previewPt = locked ?? snapPreviewPoint(p)
          plot.preview = locked == nil ? previewPt : nil
          if locked != nil { plot.assist.markLockedPoint(p, plot:plot) }
          if !picks.isEmpty { pushDraft(cursor: previewPt) }
        }

      case .changed:
        if hypot(loc.x - dragStartScreen.x, loc.y - dragStartScreen.y) > 3 { dragMoved = true }
        if selectedTool == "pen" {
          let raw = plot.world(loc)
          if let last = penPoints.last, penPoints.count < 600,
            hypot(last[0]-raw.x,last[1]-raw.y) * plot.zoom >= 2.5 {
            penPoints.append([raw.x,raw.y])
          }
          let straight = shiftHeld && dragMoved ? penPoints.first.map { [$0,[Double(p.x),Double(p.y)]] } : nil
          pushDraft(cursor:nil, stroke:straight)
          plot.refresh()
        } else if plot.dragging {
          if dragMoved {
            let dragPt = locked ?? (draggingFreePoint ? snapToGridIfNeeded(p, checkExisting: false) : p)
            plot.previewDrag(to: dragPt, mode: mode)
            restoreBeatPill.isHidden = !presentingBeat
          }
        } else if selectedTool != "move" {
          let previewPt = locked ?? snapPreviewPoint(p)
          plot.preview = locked == nil ? previewPt : nil
          if locked != nil { plot.assist.markLockedPoint(p, plot:plot) }
          if !picks.isEmpty { pushDraft(cursor: previewPt) }
          plot.refresh()
        }

      case .ended:
        plot.preview = nil
        if presentingBeat {
          if plot.dragging { _ = plot.finishDrag(dragMoved ? p : nil) }
          draggingFreePoint = false
          updateMenu()
          plot.refresh()
          return
        }
        if let nodeIdx = attachingNode {
          attachingNode = nil
          if exec(["action": "attach", "index": nodeIdx, "x": p.x, "y": p.y, "radius": radius]) != nil {
            updateMenu()
            setHint("已附着 · 可撤销")
          }
          syncStatusBar()
          plot.refresh()
          return
        }
        if selectedTool == "pen" {
          if shiftHeld, let start = penPoints.first, dragMoved { penPoints = [start,[p.x,p.y]] }
          if penPoints.count >= 2 {
            commitTool(picks: [])
          } else {
            penPoints.removeAll()
            _ = exec(["action": "clear_draft"])
          }
          plot.refresh()
          return
        }
        if plot.dragging {
          let endPt = locked ?? ((dragMoved && draggingFreePoint) ? snapToGridIfNeeded(p, checkExisting: false) : p)
          draggingFreePoint = false
          lastSnappedGrid = nil
          let moved = plot.finishDrag(dragMoved ? endPt : nil, mode: mode)
          plot.refresh()
          if dragMoved {
            setHint(moved ? "已移动 · 可撤销" : "移动失败，已还原")
            updateMenu()
            return
          }
          selectObject(at: p, radius: radius)
          return
        }
        if selectedTool == "move" || selectedTool == "select" {
          if !dragMoved { selectObject(at: p, radius: radius) }
          plot.refresh()
          return
        }
        if selectedTool == "remove" {
          if let hit = hitTest(filter: "any", at: p, radius: radius), let key = hit["key"] as? String {
            deleteWithGuard(key)
          } else {
            setHint("未点中对象")
          }
          plot.refresh()
          return
        }
        if selectedTool == "point" {
          if let pick = pencilPick {
            if pick["kind"] as? String == "node" { selectObject(at:p,radius:radius) }
            else { commitTool(picks:[pick]) }
            return
          }
          let pt = snapToGridIfNeeded(p, checkExisting: true)
          commitTool(picks: [["kind": "world", "x": pt.x, "y": pt.y]])
          return
        }
        if selectedTool == "noteText" {
          let txt = (noteField.text ?? "").trimmingCharacters(in: .whitespaces)
          if txt.isEmpty {
            let alert = UIAlertController(title: "添加文字标注", message: nil, preferredStyle: .alert)
            alert.addTextField { $0.placeholder = "输入文字（1–80 字）" }
            alert.addAction(UIAlertAction(title: "取消", style: .cancel))
            alert.addAction(UIAlertAction(title: "放置", style: .default) { [weak self, weak alert] _ in
              guard let self, let t = alert?.textFields?.first?.text else { return }
              self.noteField.text = t
              self.commitTool(picks: [["kind": "world", "x": p.x, "y": p.y]])
            })
            present(alert, animated: true)
          } else {
            commitTool(picks: [["kind": "world", "x": p.x, "y": p.y]])
          }
          return
        }
        if selectedTool == "intersection" {
          if picks.isEmpty {
            if let pick = pencilPick, pick["kind"] as? String == "intersection" {
              commitTool(picks:[pick])
              return
            }
            // Try direct single-tap crossing snap first
            if let res = session.exec([
              "action": "tool", "tool": "intersection",
              "picks": [["kind": "world", "x": p.x, "y": p.y]],
              "radius": radius, "view": plot.viewBox(),
            ]), res["ok"] as? Bool == true {
              updateMenu()
              setHint("已创建交点 · 可撤销")
              plot.refresh()
              return
            }
          }
          guard let hit = hitTest(filter: "s", at: p, radius: radius) else {
            setHint("请点选交叉处或两条线/圆/曲线/坐标轴")
            plot.refresh()
            return
          }
          picks.append(hit)
          if picks.count == 2 {
            commitTool(picks: picks)
          } else {
            setHint("已选第一条，请点选第二条")
            syncStatusBar()
          }
          plot.refresh()
          return
        }
        guard let def = MathCatalog.toolByID[selectedTool] else { return }
        if def.isMulti {
          if selectedTool == "many", picks.count >= 3,
            let first = picks.first, let fx = first["x"] as? Double, let fy = first["y"] as? Double,
            hypot((p.x - fx) * plot.zoom, (p.y - fy) * plot.zoom) <= 18
          {
            finishMultiTool()
            return
          }
          let ptPick: [String: Any]
          if let pick = pencilPick { ptPick = pick }
          else if let hit = hitTest(filter: "p", at: p, radius: radius) {
            ptPick = hit
          } else {
            let pt = snapToGridIfNeeded(p, checkExisting: false)
            ptPick = ["kind": "world", "x": pt.x, "y": pt.y]
          }
          picks.append(ptPick)
          pushDraft(cursor: snapPreviewPoint(p))
          syncStatusBar()
          plot.refresh()
          return
        }
        let pat = Array(def.pattern)
        guard picks.count < pat.count else { return }
        let expected = String(pat[picks.count])
        let chosen: [String: Any]?
        if expected == "p" {
          if let pick = pencilPick { chosen = pick }
          else if let hit = hitTest(filter: "p", at: p, radius: radius) {
            chosen = hit
          } else {
            let pt = snapToGridIfNeeded(p, checkExisting: false)
            chosen = ["kind": "world", "x": pt.x, "y": pt.y]
          }
        } else {
          chosen = hitTest(filter: expected, at: p, radius: radius)
        }
        guard let pick = chosen else {
          let labelMap = ["g": "多边形内部", "l": "直线或线段", "c": "圆或圆锥曲线", "v": "向量", "m": "圆或多边形", "s": "图形"]
          setHint("请点选\(labelMap[expected] ?? "有效对象")")
          plot.refresh()
          return
        }
        picks.append(pick)
        if picks.count >= pat.count {
          commitTool(picks: picks)
        } else {
          pushDraft(cursor: p)
          setHint(selectedTool == "fold" ? "已选多边形，请点直线或线段作为折痕" : "已选第 \(picks.count) 步，请继续（\(def.help)）")
          syncStatusBar()
        }
        plot.refresh()

      default:
        resetDraft()
      }
    }

    private var isGridSnapActive: Bool {
      snapGrid || (showGrid && autoSnapEnabled)
    }

    private func snapPreviewPoint(_ p: CGPoint) -> CGPoint {
      guard isGridSnapActive, selectedTool != "pen", selectedTool != "noteText",
        selectedTool != "intersection", selectedTool != "remove"
      else { return p }
      return snapToGridIfNeeded(p, checkExisting: true)
    }

    private func snapToGridIfNeeded(_ p: CGPoint, checkExisting: Bool) -> CGPoint {
      guard isGridSnapActive else { return p }
      let step = sf_math_grid_step(plot.zoom)
      guard step > 0, step.isFinite else { return p }
      if checkExisting && hitTest(filter: "any", at: p, radius: plot.radius / plot.zoom) != nil {
        return p
      }
      let sx = (p.x / step).rounded() * step
      let sy = (p.y / step).rounded() * step
      let gx = abs(sx) < 1e-12 ? 0 : sx
      let gy = abs(sy) < 1e-12 ? 0 : sy
      let distPt = hypot((p.x - gx) * plot.zoom, (p.y - gy) * plot.zoom)
      guard distPt <= min(10.0, step * plot.zoom * 0.25) else {
        lastSnappedGrid = nil
        return p
      }
      let snapped = CGPoint(x: gx, y: gy)
      if lastSnappedGrid != snapped {
        lastSnappedGrid = snapped
        if SMDisplayPreferences.haptics() { gridHaptic.selectionChanged() }
        gridHaptic.prepare()
      }
      return snapped
    }

    private func hitTest(filter: String, at p: CGPoint, radius: Double) -> [String: Any]? {
      guard let res = session.exec([
        "action": "hit",
        "filter": filter,
        "x": p.x,
        "y": p.y,
        "radius": radius,
        "view": plot.viewBox(),
      ]),
        let pick = res["pick"] as? [String: Any]
      else { return nil }
      return pick
    }

    private func selectObject(at p: CGPoint, radius: Double) {
      guard !presentingBeat else { return }
      let previous = selectedKey
      let key = (pencilPick?["index"] as? Int).map { "n\($0)" }
        ?? hitTest(filter: "any", at: p, radius: radius)?["key"] as? String
      var payload: [String: Any] = ["action": "select"]
      if let key { payload["key"] = key }
      _ = exec(payload)
      selectedKey = key
      pickMetric(key)
      updateMenu()
      guard let key, let item = nodesState.first(where: { $0["id"] as? String == key }) else { return }
      let anchor = plot.convert(dragStartScreen, to: stage.micro)
      if let angle = item["foldAngle"] as? Double, let index = item["index"] as? Int {
        showFold(index, angle, anchor)
      } else if let previous, let first = nodesState.first(where: { $0["id"] as? String == previous }),
        constructionPalette.offer(first, item, perform: { [weak self] tool, indices in
          self?.constructPair(tool, indices, anchor)
        }) {
        constructionPalette.place(in: stage.micro, at: anchor)
      } else if item["isPoly"] as? Bool == true, let vertices = item["nums"] as? [Int], vertices.count == 3 {
        constructionPalette.triangle(vertices) { [weak self] tool, ids in
          self?.constructPair(tool, ids, anchor)
        }
        constructionPalette.place(in: stage.micro, at: anchor)
      }
    }

    private func constructPair(_ tool: String, _ indices: [Int], _ anchor: CGPoint) {
      constructionPalette.dismiss()
      let pair: [BoardFields] = indices.map { ["kind": "node", "index": $0] }
      guard exec(["action":"tool","tool":tool,"picks":pair,"view":plot.viewBox()]) != nil else { return }
      runBoard(["action":"select"])
      if tool == "fold" { showNewFold(at: anchor) }
    }

    private func showNewFold(at anchor: CGPoint) {
      guard let node = nodesState.last, let index = node["index"] as? Int,
        let angle = node["foldAngle"] as? Double else { return }
      chooseTool("move")
      showFold(index, angle, anchor)
      setHint("拖动滑块或点播放演示翻折 · 选中翻折后的多边形可再次调整")
    }

    private func showFold(_ index: Int, _ angle: Double, _ anchor: CGPoint) {
      pause()
      constructionPalette.fold(angle: angle) { [weak self] value, end in
        guard let self, self.session.apply(end ? 37 : 36, CGPoint(x:value,y:0), slot:Int32(index)) else { return }
        self.plot.refresh()
        if end { self.updateMenu() } else { self.hud.refresh(fast: true) }
      }
      constructionPalette.place(in: stage.micro, at: anchor)
    }

    private func commitViewport() {
      let tl = plot.world(.zero)
      let br = plot.world(CGPoint(x: plot.bounds.width, y: plot.bounds.height))
      _ = session.apply(28, tl, br)
    }

    @objc private func pan(_ g: UIPanGestureRecognizer) {
      if g.state == .began {
        constructionPalette.dismiss()
        resetDraft()
        savedCenter = plot.centerWorld
      }
      let t = g.translation(in: plot)
      plot.centerWorld = CGPoint(
        x: savedCenter.x - t.x / plot.zoom,
        y: savedCenter.y + t.y / plot.zoom)
      if g.state == .ended { commitViewport() }
      plot.refresh()
    }

    @objc private func pinch(_ g: UIPinchGestureRecognizer) {
      if g.state == .began {
        constructionPalette.dismiss()
        resetDraft()
        anchor = plot.world(g.location(in: plot))
        zoomStart = plot.zoom
      }
      plot.zoom = max(1, min(1e6, zoomStart * g.scale))
      let p = plot.world(g.location(in: plot))
      plot.centerWorld.x += anchor.x - p.x
      plot.centerWorld.y += anchor.y - p.y
      if g.state == .ended { commitViewport() }
      plot.refresh()
    }
  }

extension NativeMathBoard {
  private func runBoard(_ payload: [String: Any]) {
    guard exec(payload) != nil else { return }
    updateMenu()
    plot.refresh()
  }

  private var brandState: SMBrandPopoverView.State {
    .init(workspace: workspaceMode, autoMark: autoMark, compassMode: compassMode, grid: showGrid, snap: isGridSnapActive,
          axes: showAxes, degrees: angleDeg, exact: exactLabels, dual: dualView, paper: paperTheme,
          sketch: drawLayer == "construction", visibility: constructionVis, onlyBeat: onlyThisBeat,
          hasBeats: !directorBeats.isEmpty, directing: directorEnabled, sandbox: useDebugSandboxFile,
          canInsert: prepareCard != nil, canRead: cardSource != nil, canUndoCard: undoCard != nil)
  }

  @objc private func openBrandPanel() {
    constructionPalette.dismiss()
    view.endEditing(true)
    if !editor.isHidden { closeExpression() }
    let panel = SMBrandPopoverView(in: stage.modal, anchor: topLeft, model: brandState) { [weak self] action in
      self?.handleBrandAction(action)
    }
    brandPanel = panel
  }

  private func handleBrandAction(_ action: SMBrandPopoverView.Action) {
    switch action {
    case .workspace(let mode): setWorkspaceMode(mode)
    case .grid:
      resetDraft()
      let on = !showGrid
      guard session.apply(39) else { return }
      autoSnapEnabled = on
      if snapGrid != on { _ = session.apply(40) }
      updateMenu()
      plot.refresh()
    case .snap:
      resetDraft()
      let on = !brandState.snap
      if snapGrid != on { _ = session.apply(40) }
      autoSnapEnabled = on
      updateMenu()
      plot.refresh()
    case .axes:
      resetDraft()
      if session.apply(41) { updateMenu(); plot.refresh() }
    case .angle:
      resetDraft()
      runBoard(["action": "toggle_angle_unit"])
    case .exact: runBoard(["action": "set_m11_options", "exactLabels": !exactLabels])
    case .dual: runBoard(["action": "set_m11_options", "dualView": !dualView])
    case .zoomOut, .zoomIn, .origin:
      resetDraft()
      switch action {
      case .zoomOut: plot.zoom = max(1, plot.zoom * 0.8)
      case .zoomIn: plot.zoom = min(1e6, plot.zoom * 1.25)
      default: plot.centerWorld = .zero; plot.zoom = 62
      }
      commitViewport()
      plot.refresh()
    case .fit: fitAll()
    case .hide:
      if workspaceMode != "2d" { setWorkspaceMode("2d") }
      toggleAllOverlays()
    case .paper(let theme):
      paperTheme = theme
      overrideUserInterfaceStyle = theme.isDark ? .dark : .light
      applyThemeColors()
      plot.refresh()
    case .marks: runBoard(["action":"teaching", "autoMark":!autoMark])
    case .compass(let mode): runBoard(["action":"teaching", "compassMode":mode])
    case .sketch: sketchToggle()
    case .visibility(let mode): runBoard(["action": "set_construction_vis", "vis": mode])
    case .onlyBeat: runBoard(["action": "director_set_only_this_beat", "enabled": !onlyThisBeat])
    case .split:
      runBoard(["action": "director_auto_split"])
      setHint(directorEnabled ? "导演模式已启动" : "暂无可拆分的正式对象")
    case .director: runBoard(["action": "director_set", "enabled": !directorEnabled])
    case .clearDirector: runBoard(["action": "director_clear"])
    case .save: save()
    case .open: reopen()
    case .export(let update): exportPlot(update)
    case .movie: chooseMovie()
    case .tikz: exportTikz()
    case .handouts: handouts()
    case .readCard:
      guard let model = cardSource?() else { return }
      pause()
      openCardModel(model)
    case .undoCard:
      invalidateExport()
      setHint(undoCard?() ?? "")
    case .demo(let demo):
      setWorkspaceMode("2d")
      loadDemo(demo)
    case .layers:
      setWorkspaceMode("2d")
      if collapsed { toggleDrawer() }
      selectTab(2)
    case .settings: presentAppSettings()
    case .clear: confirmClear()
    }
  }

  private func installStage() {
    stage.install(in: view)
    makePill(editor, interactive: true)
    makePill(presentBar, interactive: true)
    presentBar.spacing = 4
    presentBar.alignment = .center
    presentBar.isHidden = true
    let replayButton = SFDesignTokens.button()
    replayButton.setTitle("↻ 重播", for: .normal)
    replayButton.titleLabel?.font = .systemFont(ofSize: 13, weight: .semibold)
    replayButton.contentEdgeInsets = UIEdgeInsets(top: 0, left: 12, bottom: 0, right: 12)
    replayButton.layer.cornerRadius = 18
    replayButton.layer.cornerCurve = .continuous
    replayButton.heightAnchor.constraint(equalToConstant: 36).isActive = true
    replayButton.accessibilityLabel = "重播当前分镜"
    replayButton.addTarget(self, action: #selector(replayCurrentBeat), for: .touchUpInside)
    let exitPresentButton = SFDesignTokens.button()
    exitPresentButton.setTitle("退出", for: .normal)
    exitPresentButton.titleLabel?.font = .systemFont(ofSize: 13, weight: .semibold)
    exitPresentButton.contentEdgeInsets = UIEdgeInsets(top: 0, left: 12, bottom: 0, right: 12)
    exitPresentButton.layer.cornerRadius = 18
    exitPresentButton.layer.cornerCurve = .continuous
    exitPresentButton.heightAnchor.constraint(equalToConstant: 36).isActive = true
    exitPresentButton.accessibilityLabel = "退出演播"
    exitPresentButton.addTarget(self, action: #selector(toggleShow), for: .touchUpInside)
    presentBar.addArrangedSubview(replayButton)
    presentBar.addArrangedSubview(hudSep())
    presentBar.addArrangedSubview(exitPresentButton)
    editor.isHidden = true
    readingPill.isHidden = true
    readingPill.isUserInteractionEnabled = false
    readingPill.applyCornerRadius(18)
    readingPill.applyMaterial(
      solidColor: isDarkTheme ? UIColor(red: 0.137, green: 0.149, blue: 0.173, alpha: 1) : .white,
      borderColor: hairline, borderWidth: hairlineWidth, shadowOpacity: isDarkTheme ? 0.28 : 0.07,
      interactive: true)
    readingPill.stack.layoutMargins = UIEdgeInsets(top: 0, left: 12, bottom: 0, right: 12)
    readingPill.stack.isLayoutMarginsRelativeArrangement = true
    readingPill.stack.alignment = .center
    reading.font = .monospacedDigitSystemFont(ofSize: 13.5, weight: .semibold)
    reading.textColor = ink
    readingPill.stack.addArrangedSubview(reading)
    edge.backgroundColor = MathSVGIcon.colorFromHex("#1D4ED8")
    edge.isUserInteractionEnabled = false
    laser.backgroundColor = edge.backgroundColor?.withAlphaComponent(0.55)
    divider.addGestureRecognizer(
      UIPanGestureRecognizer(target: self, action: #selector(resizeSplit)))
    for v in [plot, derivPanel, scan, divider] { stage.canvas.addSubview(v) }
    plot.translatesAutoresizingMaskIntoConstraints = false
    NSLayoutConstraint.activate([
      plot.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      plot.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      plot.topAnchor.constraint(equalTo: view.topAnchor),
      plot.bottomAnchor.constraint(equalTo: view.bottomAnchor)
    ])
    formulas.backgroundColor = .clear
    formulas.isOpaque = false
    stage.laser.addSubview(laser)
    stage.content.addSubview(formulas)
    for v in [readingPill, statusBar] { stage.micro.addSubview(v) }
    for v in [
      edge, topLeft, selectionMath, selectionStyle, topRight, directorBar, restoreBeatPill, focusExitPill,
      presentBar,
    ] {
      stage.chrome.addSubview(v)
    }
    stage.drawer.addSubview(dock)
    stage.drawer.addSubview(dockHandle)
    stage.modal.addSubview(editor)
    chromeManager.installToast(in: stage.chrome)
    for item in [dock, derivPanel, scan] {
      item.layer.cornerRadius = 22
      item.layer.cornerCurve = .continuous
      item.clipsToBounds = true
      attachGlassBackdrop(to: item, cornerRadius: 22, interactive: false)
      updateGlassBackdrop(for: item)
    }
    for b in [sketchButton, visibilityButton, formulaButton] {
      b.titleLabel?.font = .systemFont(ofSize: 13, weight: .semibold)
      b.contentEdgeInsets = UIEdgeInsets(top: 0, left: 12, bottom: 0, right: 12)
      b.layer.cornerRadius = 18
      b.layer.cornerCurve = .continuous
      b.heightAnchor.constraint(equalToConstant: 36).isActive = true
    }
    topLeft.addArrangedSubview(hudSep())
    topLeft.addArrangedSubview(sketchButton)
    topLeft.addArrangedSubview(visibilityButton)
    sketchButton.addTarget(self, action: #selector(sketchToggle), for: .touchUpInside)
    visibilityButton.addTarget(self, action: #selector(cycleVisibility), for: .touchUpInside)
    visibilityButton.addGestureRecognizer(
      UILongPressGestureRecognizer(target: self, action: #selector(peekSketch)))
    formulaButton.setTitle("＝ 算式", for: .normal)
    syncFormulaButtonColor()
    formulaButton.addTarget(self, action: #selector(newExpression), for: .touchUpInside)
    directorModeToggleBtn.configuration?.baseForegroundColor = .white
    directorModeToggleBtn.configuration?.background.backgroundColor = MathSVGIcon.colorFromHex(
      "#1F2937")
    directorModeToggleBtn.configuration?.background.cornerRadius = 18
    directorModeToggleBtn.configuration?.contentInsets = NSDirectionalEdgeInsets(
      top: 0, leading: 12, bottom: 0, trailing: 12)
    installHUD()
  }

  @objc private func resizeSplit(_ g: UIPanGestureRecognizer) {
    split = max(0.4, min(0.74, g.location(in: view).x / max(1, plot.frame.width + scanWidth)))
    view.setNeedsLayout()
  }
  private var scanWidth: CGFloat { (scan.open ? scan : derivPanel).frame.width + 12 }

  private func toggleDrawer() {
    collapsed.toggle()
    if !collapsed && view.bounds.width < 1500 {
      scan.close()
      if dualView { runBoard(["action": "set_m11_options", "dualView": false]) }
    }
    view.setNeedsLayout()
  }

  private func layoutStage(_ bounds: CGRect, top: CGFloat, bottom: CGFloat) {
    let w = bounds.width
    let h = bounds.height
    let board = workspaceMode == "2d"
    let show = presentingBeat && board
    let hide = focusMode || show
    let dual = board && !overlaysHidden && !focusMode && (scan.open || (dualView && !curvesState.isEmpty))
    if dual && w < 1500 { collapsed = true }
    let wantDock = !overlaysHidden && !collapsed && !hide && board
    let width = min(panelWidth, w - 24)
    let free = !wantDock ? w : max(1, w - width - 24)
    let narrowTop = w < 660
    let rightY = top + (narrowTop ? 50 : 0)
    let y = rightY + 54
    dock.frame = CGRect(x: w - width - 12, y: y, width: width, height: max(1, h - y - bottom))
    if dock.isHidden && wantDock {
      SFMotion.animatePresence(dock, show: true, slideOffsetX: 24)
    } else if !wantDock {
      dock.isHidden = true
    }
    dockHandle.isHidden = !wantDock || narrow
    dockHandle.frame = CGRect(x: dock.frame.minX - 8, y: y, width: 16, height: dock.frame.height)
    keys.isHidden = folded ?? (dock.frame.height < 480)
    foldKey.setTitle(keys.isHidden ? "展开 ⌃" : "收起 ⌄", for: .normal)
    keyHeight.constant = min(220, max(136, dock.frame.height * 0.27))
    mark(toggleDockBtn, wantDock)
    toggleDockBtn.backgroundColor = wantDock
      ? accent.withAlphaComponent(0.14) : .clear
    toggleDockBtn.tintColor = wantDock ? accent : ink2
    toggleDockBtn.layer.cornerRadius = 18
    toggleDockBtn.layer.cornerCurve = .circular
    let stageW = narrow && !dual ? w : free
    let left = dual ? floor(stageW * split) : stageW
    // Keep Metal canvas 100% edge-to-edge behind all floating glass capsules, drawers, and dual viewports.
    plot.isHidden = !board
    if board { fitDocument() }
    let card = CGRect(
      x: left + 10, y: y, width: max(1, free - left - 22), height: max(1, h - y - bottom))
    let opening = derivPanel.isHidden && scan.isHidden
    derivPanel.isHidden = !dual || scan.open
    scan.isHidden = !dual || !scan.open
    divider.isHidden = !dual
    if dual {
      let panel: UIView = scan.open ? scan : derivPanel
      panel.frame = card
      divider.frame = CGRect(x: left - 6, y: card.minY, width: 22, height: card.height)
      derivGrabber.frame = CGRect(
        x: (divider.bounds.width - 4) / 2, y: (divider.bounds.height - 44) / 2, width: 4, height: 44)
      if !scan.open {
        derivSurface.frame = derivPanel.bounds
        derivHeader.frame = CGRect(x: 0, y: 8, width: max(1, card.width), height: 34)
        derivReadoutLabel.isHidden = card.width < 260
        syncDerivSurface()
      }
      if opening { SFMotion.animatePresence(panel, show: true, slideOffsetX: 28) }
    }
    updateLaser()
    if let lab = embeddedLabVC {
      lab.view.frame =
        workspaceMode == "geometry" ? bounds : CGRect(x: 0, y: y, width: w, height: max(1, h - y))
    }
    topLeft.isHidden = hide || workspaceMode == "geometry"
    topRight.isHidden = hide || !board
    sketchButton.isHidden = !board
    visibilityButton.isHidden = !board
    let topLeftW = min(
      max(44, w - 24),
      ceil(topLeft.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize).width))
    topLeft.frame = CGRect(x: 12, y: top, width: topLeftW, height: 44)
    brandPanel?.setNeedsLayout()
    let topRightW = min(
      max(44, w - 24),
      ceil(topRight.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize).width))
    topRight.frame = CGRect(x: w - 12 - topRightW, y: rightY, width: topRightW, height: 44)
    focusExitPill.isHidden = !focusMode
    let focusExitW = max(108, ceil(focusExitPill.sizeThatFits(CGSize(width: 240, height: 44)).width) + 24)
    focusExitPill.frame = CGRect(x: w - 12 - focusExitW, y: top, width: focusExitW, height: 44)
    edge.isHidden = hide || !board || drawLayer != "construction"
    edge.frame = CGRect(x: 0, y: 0, width: w, height: 2)
    let selected = board && !hide && selectionState != nil && editor.isHidden
      && !(narrow && wantDock)
    let available = max(1, left - 24)
    let keyboardTop = view.keyboardLayoutGuide.layoutFrame.minY
    let bottomEdge = min(h - view.safeAreaInsets.bottom, keyboardTop > 0 ? keyboardTop : h)
    let styleY = max(y + 52, bottomEdge - 16 - 44)
    selectionMath.place(centerX: left / 2, top: y, available: available, visible: selected)
    selectionStyle.place(centerX: left / 2, top: styleY, available: available, visible: selected)
    let single = !directorEnabled || directorBeats.count < 2
    directorBar.isHidden = selected || !board || focusMode || (!dock.isHidden && narrow)
    directorBar.alpha = show ? 0.96 : 1
    directorPrevBtn.isHidden = single
    directorNextBtn.isHidden = single
    directorTextStack.isHidden = !(show && single)
    directorSubLabel.isHidden = true
    directorDotsStack.isHidden = single
    directorCaptureBtn.isHidden = show
    let captureTitle = single ? "＋ 下一镜" : "＋"
    if directorCaptureBtn.configuration?.title != captureTitle {
      directorCaptureBtn.configuration?.title = captureTitle
    }
    directorBar.layoutIfNeeded()
    let intrinsicDirectorW = ceil(
      directorBar.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize).width)
    let dw = min(max(44, left - 24), max(44, intrinsicDirectorW))
    directorBar.frame = CGRect(
      x: single && !show ? left - dw - 12 : (left - dw) / 2, y: h - bottom - 44, width: dw,
      height: 44)
    presentBar.isHidden = !show
    let presentW = ceil(presentBar.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize).width)
    presentBar.frame = CGRect(x: (w - presentW) / 2, y: top, width: max(44, presentW), height: 44)
    restoreBeatPill.isHidden = !show || !directorDirty
    restoreBeatPill.frame = CGRect(x: left / 2 - 60, y: h - bottom - 90, width: 120, height: 36)
    statusBar.isHidden = selected || !board || hide || !shouldShowStatusBar()
    let sw = min(
      max(1, left - 24),
      max(180, statusBar.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize).width))
    statusBar.frame = CGRect(x: (left - sw) / 2, y: h - bottom - 92, width: sw, height: 36)
    formulas.isHidden = !board || focusMode || (narrow && !dock.isHidden)
    formulas.isUserInteractionEnabled = !show
    formulas.safeInsets = UIEdgeInsets(top: selected ? 52 : 10, left: 12, bottom: 16, right: 12)
    formulas.frame = CGRect(x: 0, y: y, width: left, height: max(1, h - y - bottom - 54))
    let ew = min(620, w - 24)
    editor.frame = CGRect(x: (w - ew) / 2, y: y, width: ew, height: 54)
  }

  private func updateLaser() {
    laser.isHidden = derivPanel.isHidden || derivCursorX == nil
    guard let x = derivCursorX else { return }
    laser.frame = CGRect(
      x: plot.bounds.midX + (x - plot.centerWorld.x) * plot.zoom, y: 0, width: 1.5,
      height: plot.bounds.height)
  }

  private func syncPresentation() {
    let id =
      directorBeats.indices.contains(directorBeat)
      ? directorBeats[directorBeat]["id"] as? String : nil
    let current = presentingBeat ? id : nil
    if current != lastBeat {
      lastBeat = current
      startReveal()
    }
  }
  private func startReveal() {
    stopReveal()
    guard presentingBeat, !UIAccessibility.isReduceMotionEnabled else { return }
    revealStart = CACurrentMediaTime()
    session.exec(["action": "reveal", "progress": 0])
    revealLink = CADisplayLink(target: self, selector: #selector(revealFrame))
    revealLink?.preferredFramesPerSecond = view.window?.screen.maximumFramesPerSecond ?? 60
    revealLink?.add(to: .main, forMode: .common)
  }
  @objc private func replayCurrentBeat() {
    guard presentingBeat else { return }
    startReveal()
    plot.refresh()
  }
  private func stopReveal() {
    guard let link = revealLink else { return }
    link.invalidate()
    revealLink = nil
    session.exec(["action": "reveal", "progress": 1])
    plot.refresh()
  }
  @objc private func revealFrame() {
    let progress = (CACurrentMediaTime() - revealStart) / 0.42
    if progress >= 1 {
      stopReveal()
      return
    }
    _ = session.apply(38, CGPoint(x: progress, y: 0))
    plot.refresh()
  }
  @objc private func stepBack() { step(-1) }
  @objc private func stepForward() { step(1) }
  private func step(_ d: Int) { runBoard(["action": "director_step", "delta": d]) }
  @objc private func toggleShow() { directorModeToggleBtn.sendActions(for: .touchUpInside) }
  @objc private func nextBeat() { directorCaptureBtn.sendActions(for: .touchUpInside) }
  @objc private func sketchToggle() {
    runBoard([
      "action": "set_draw_layer", "layer": drawLayer == "construction" ? "formal" : "construction",
    ])
  }
  @objc private func cycleVisibility() {
    runBoard([
      "action": "set_construction_vis",
      "vis": ["hidden": "visible", "visible": "ghost", "ghost": "hidden"][constructionVis]
        ?? "visible",
    ])
  }
  @objc private func peekSketch(_ g: UILongPressGestureRecognizer) {
    if g.state == .began && constructionVis == "hidden" {
      peek = constructionVis
      session.exec(["action": "peek", "enabled": true])
      plot.refresh()
    } else if [.ended, .cancelled, .failed].contains(g.state), peek != nil {
      peek = nil
      session.exec(["action": "peek", "enabled": false])
      plot.refresh()
    }
  }
  private func classroomKeys() -> [UIKeyCommand] {
    guard !isEditingTextInput, workspaceMode == "2d" else { return [] }
    let play = UIKeyCommand(input: "\u{F708}", modifierFlags: [], action: #selector(toggleShow))
    if presentingBeat {
      return [
        play,
        UIKeyCommand(
          input: UIKeyCommand.inputEscape, modifierFlags: [], action: #selector(toggleShow)),
        UIKeyCommand(input: "r", modifierFlags: [], action: #selector(replayCurrentBeat)),
        UIKeyCommand(input: "h", modifierFlags: [], action: #selector(toggleAllOverlays)),
      ]
        + [UIKeyCommand.inputLeftArrow, UIKeyCommand.inputRightArrow, " ", "\u{F72C}", "\u{F72D}"]
        .enumerated().map { i, k in
          UIKeyCommand(
            input: k, modifierFlags: [],
            action: i == 0 || i == 3 ? #selector(stepBack) : #selector(stepForward))
        }
    }
    return [
      play, UIKeyCommand(input: "x", modifierFlags: [], action: #selector(sketchToggle)),
      UIKeyCommand(input: "h", modifierFlags: [], action: #selector(toggleAllOverlays)),
      UIKeyCommand(input: "=", modifierFlags: [], action: #selector(newExpression)),
      UIKeyCommand(input: "\r", modifierFlags: .shift, action: #selector(nextBeat)),
    ]
  }
}

extension NativeMathBoard {
  private func installHUD() {
    formulas.host = self
    hud.install(session, formulas, scan)
    hud.redraw = { [weak self] in self?.plot.refresh() }
    hud.commit = { [weak self] rows in self?.runBoard(["action": "formula_batch", "cards": rows]) }
    hud.graph = { [weak self] expr in self?.plotMetric(expr) }
    formulas.onEdit = { [weak self] i in
      guard let self, self.hud.doc.cards.indices.contains(i) else { return }
      let card = self.hud.doc.cards[i]
      self.editExpression(card.expr, id: card.id)
    }
    scan.exit = { [weak self] in
      self?.scan.close()
      self?.view.setNeedsLayout()
    }
    scan.drive = { [weak self] t, end in
      guard let self,
        let i = self.nodesState.firstIndex(where: {
          ["glider", "curvePoint"].contains($0["type"] as? String ?? "")
        })
      else { return }
      guard self.exec(["action": "drive", "index": i, "t": t, "end": end]) != nil else { return }
      if end { self.updateMenu() } else { self.hud.refresh(fast: true) }
      self.plot.refresh()
    }
    expression.delegate = self
    expression.autocapitalizationType = .none
    expression.autocorrectionType = .no
    expression.placeholder = "输入算式，或点选图元"
    expression.font = .monospacedDigitSystemFont(ofSize: 19, weight: .medium)
    expression.addTarget(self, action: #selector(checkExpression), for: .editingChanged)
    feedback.font = .systemFont(ofSize: 13)
    feedback.widthAnchor.constraint(lessThanOrEqualToConstant: 145).isActive = true
    feedback.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    editor.alignment = .center
    editor.spacing = 10
    editor.layoutMargins = UIEdgeInsets(top: 6, left: 18, bottom: 6, right: 14)
    editor.addArrangedSubview(expression)
    editor.addArrangedSubview(feedback)
    for (title, sel) in [("钉住", #selector(submitExpression)), ("取消", #selector(closeExpression))] {
      let button = UIButton(type: .system)
      button.setTitle(title, for: .normal)
      button.addTarget(self, action: sel, for: .touchUpInside)
      editor.addArrangedSubview(button)
    }
  }

  private func syncHUD() {
    let ids =
      directorEnabled && directorBeats.indices.contains(directorBeat)
      ? directorBeats[directorBeat]["pinnedFormulaIds"] as? [String] : nil
    hud.sync(
      nodesState, pinnedFormulas, visible: ids, vis: constructionVis,
      parameters: Dictionary(uniqueKeysWithValues: parameters.map { ($0.name, $0.value) }))
    if selectedKey == nil {
      selectedMetrics = []
      addingMetric = false
    } else if let key = selectedKey, !addingMetric {
      selectedMetrics = hud.token(key).map { [$0] } ?? []
    }
    syncSelectionBars()
  }

  private func syncSelectionBars() {
    var choices = [String]()
    if selectedMetrics.count >= 2 {
      let a = selectedMetrics[0], b = selectedMetrics[1]
      choices = ["\(a)+\(b)", "abs(\(a)-\(b))", "\(a)/\(b)", "\(a)*\(b)", "\(a)²+\(b)²", "\(b)/\(a)"]
      if selectedMetrics.count == 3 {
        let c = selectedMetrics[2]
        choices = ["\(a)+\(b)+\(c)", "(\(a)+\(b))/\(c)", "\(a)*\(b)*\(c)", "\(a)²+\(b)²+\(c)²"]
      }
      choices = choices.filter { hud.metadata($0)["ok"] as? Bool == true }
    }
    selectionState = SelectionBarState(key: selectedKey, curves: curvesState, nodes: nodesState,
      directorCount: directorEnabled ? directorBeats.count : 0, currentBeat: directorBeat,
      metrics: selectedMetrics, reading: selectedMetrics.first.map(hud.read) ?? "",
      combinations: choices, addingMetric: addingMetric, attaching: attachingNode != nil,
      playing: clock != nil, paper: paperTheme)
    selectionMath.update(selectionState)
    selectionStyle.update(selectionState)
    view.setNeedsLayout()
  }

  private func plotMetric(_ expr: String) {
    if expr.isEmpty {
      scan.close()
      view.setNeedsLayout()
      return
    }
    guard hud.plot(expr) else {
      let alert = UIAlertController(
        title: "需要路径动点", message: "先用工具在对象或曲线上添加动点，再绘制函数。", preferredStyle: .alert)
      alert.addAction(UIAlertAction(title: "知道了", style: .default))
      present(alert, animated: true)
      return
    }
    if view.bounds.width < 1500 { collapsed = true }
    if dualView { runBoard(["action": "set_m11_options", "dualView": false]) }
    view.setNeedsLayout()
  }

  private func showReading(_ g: UIHoverGestureRecognizer, point: CGPoint) {
    guard !presentingBeat, selectedKey == nil, g.state == .changed,
      let key = hitTest(filter: "any", at: point, radius: 10 / plot.zoom)?["key"] as? String,
      let name = hud.token(key)
    else {
      if !readingPill.isHidden {
        lastReadingKey = ""
        SFMotion.animatePresence(readingPill, show: false)
      }
      return
    }
    reading.text = hud.read(name)
    reading.textColor = ink
    let size = reading.sizeThatFits(CGSize(width: 280, height: 36))
    let pillW = size.width + 24
    let p = g.location(in: plot)
    readingPill.frame = CGRect(
      x: max(8, min(plot.bounds.width - pillW - 8, p.x + 12)), y: max(82, p.y - 44),
      width: pillW, height: 36)
    if readingPill.isHidden || lastReadingKey != key {
      lastReadingKey = key
      if readingPill.isHidden { SFMotion.animatePresence(readingPill, show: true) }
    }
  }

  private func pickMetric(_ key: String?) {
    guard let key, let t = hud.token(key) else {
      addingMetric = false
      selectedMetrics = []
      return
    }
    if !addingMetric {
      selectedMetrics = [t]
    } else if let i = selectedMetrics.firstIndex(of: t) {
      selectedMetrics.remove(at: i)
    } else if selectedMetrics.count < 3 {
      selectedMetrics.append(t)
    }
  }
  private func syncFormulaButtonColor() {
    let active = !editor.isHidden
    let color = active ? accent : ink
    formulaButton.backgroundColor = active ? accent.withAlphaComponent(0.14) : .clear
    formulaButton.setTitleColor(color, for: .normal)
    formulaButton.tintColor = color
  }

  @objc private func toggleAllOverlays() {
    overlaysHidden.toggle()
    applyOverlayVisibility()
  }

  @objc private func doubleTapBlank(_ tap: UITapGestureRecognizer) {
      guard pencilPress == nil else { return }
    let point = plot.world(tap.location(in: plot))
    guard hitTest(filter: "any", at: point, radius: 16 / plot.zoom) == nil else { return }
    toggleAllOverlays()
  }

  private func applyOverlayVisibility() {
    brandPanel?.dismiss()
    if overlaysHidden {
      view.endEditing(true)
      closeExpression()
    }
    let targets = [stage.chrome, stage.micro, stage.drawer, stage.content, stage.modal, stage.laser]
    view.setNeedsLayout()
    UIView.animate(withDuration: UIAccessibility.isReduceMotionEnabled ? 0.1 : 0.22,
                   delay: 0, options: [.beginFromCurrentState, .curveEaseInOut]) {
      for layer in targets { layer.alpha = self.overlaysHidden ? 0 : 1 }
    }
  }

  @objc private func newExpression() { editExpression("", id: nil) }
  private func editExpression(_ value: String, id: String?) {
    editingID = id
    expression.text = value
    editor.isHidden = false
    syncFormulaButtonColor()
    expression.becomeFirstResponder()
    checkExpression()
    view.setNeedsLayout()
  }
  @objc private func closeExpression() {
    expression.resignFirstResponder()
    editor.isHidden = true
    editingID = nil
    syncFormulaButtonColor()
    view.setNeedsLayout()
  }
  @objc private func checkExpression() {
    let text = expression.text ?? ""
    let meta = hud.metadata(text)
    feedback.text =
      text.isEmpty
      ? ""
      : meta["error"] as? String
        ?? ((hud.evaluate(text)["value"] as? Double).map { "= " + SMDisplayPreferences.number($0) } ?? "未定义")
  }
  @objc private func submitExpression() {
    let text = expression.text ?? ""
    guard text.count <= 256, hud.metadata(text)["ok"] as? Bool == true else {
      checkExpression()
      return
    }
    if let id = editingID {
      runBoard(["action": "update_pinned_formula", "id": id, "expr": text])
    } else {
      pin(text)
    }
    closeExpression()
  }
  private func pin(_ expr: String) {
    let topSafeY = max(96, view.safeAreaInsets.top + 72)
    let bottomLimit = max(topSafeY, view.bounds.height - max(12, view.safeAreaInsets.bottom) - 110)
    let targetY = min(bottomLimit, topSafeY + CGFloat(hud.doc.cards.count) * 76)
    runBoard([
      "action": "pin_formula", "expr": expr, "x": 24, "y": targetY,
      "showExact": false,
    ])
  }

  func pencilInteractionDidTap(_ interaction: UIPencilInteraction) {
    guard workspaceMode == "2d" else { return }
    switch SMDisplayPreferences.pencil {
    case 1: undoEdit()
    case 2: toggleAllOverlays()
    default: sketchToggle()
    }
  }

  @available(iOS 17.5, *)
  func pencilInteraction(
    _ interaction: UIPencilInteraction,
    didReceiveSqueeze squeeze: UIPencilInteraction.Squeeze
  ) {
    guard squeeze.phase == .ended else { return }
    handlePencilToggle()
  }

  private func handlePencilToggle() {
    guard workspaceMode == "2d" else { return }
    let topY = max(12, view.safeAreaInsets.top + 8) + 54
    if presentingBeat {
      // Whiteboard ink was intentionally removed; double-tap replays current beat reveal.
      replayCurrentBeat()
      chromeManager.showToast(
        "已重播当前分镜", in: view.bounds, topY: topY,
        isDark: isDarkTheme, ink: ink, hairline: hairline, hairlineWidth: hairlineWidth)
    } else {
      sketchToggle()
      let msg = drawLayer == "construction" ? "已切换至草图构造层" : "已切换至正式层"
      chromeManager.showToast(
        msg, in: view.bounds, topY: topY,
        isDark: isDarkTheme, ink: ink, hairline: hairline, hairlineWidth: hairlineWidth)
    }
  }
}

extension NativeMathBoard {
  private func handouts() {
    guard let bytes = session.snapshot() else { return }
    let size = plot.bounds.size
    let center = plot.centerWorld
    let zoom = plot.zoom
    let count = max(1, directorBeats.count)
    DispatchQueue.global(qos: .userInitiated).async { [weak self] in
      let files = LessonExport.render(bytes, size: size, center: center, zoom: zoom, count: count)
      DispatchQueue.main.async { [weak self] in
        guard let self else { return }
        guard let files else {
          self.setHint("生成讲义失败")
          return
        }
        let share = UIActivityViewController(activityItems: files, applicationActivities: nil)
        share.popoverPresentationController?.sourceView = self.brandLogoBtn
        share.popoverPresentationController?.sourceRect = self.brandLogoBtn.bounds
        share.completionWithItemsHandler = { _, _, _, _ in
          if let dir = files.first?.deletingLastPathComponent() {
            try? FileManager.default.removeItem(at: dir)
          }
        }
        self.present(share, animated: true)
      }
    }
  }
}

extension NativeMathBoard: SelectionBarDelegate {
  func selectionBarNeedsLayout() { view.setNeedsLayout() }

  func selectionBar(_ state: SelectionBarState, didChoose action: SelectionBarAction) {
    guard state.key == selectedKey else { return }
    constructionPalette.dismiss()
    let key = state.key, idx = state.index
    func style(_ field: String, _ value: Any) {
      // A first partial style edit would otherwise replace the engine's default color and dash.
      var payload: BoardFields = ["action": "style", "key": key, "color": state.color, "dash": state.dash]
      payload[field] = value
      runBoard(payload)
    }
    switch action {
    case .close:
      attachingNode = nil
      syncStatusBar()
      runBoard(["action": "select"])
    case .coordinates: promptPointCoords(idx)
    case .attach:
      attachingNode = attachingNode == nil ? idx : nil
      if attachingNode != nil {
        chromeManager.showToast("请点选要附着的直线、圆或曲线", in: view.bounds,
          topY: selectionMath.frame.maxY + 8, isDark: isDarkTheme,
          ink: ink, hairline: hairline, hairlineWidth: hairlineWidth)
      }
      syncStatusBar()
    case .pause: pause()
    case .detach: runBoard(["action": "detach", "index": idx])
    case .animate:
      guard session.apply(32, slot: Int32(idx)) else { return }
      driver = idx
      orbiting = true
      startClock()
    case .tangent: promptAnalysisEdit(idx, isTangent: true)
    case .interval: promptAnalysisEdit(idx, isTangent: false)
    case .analyze(let command, let title): analyze(Int32(idx), command, title)
    case .derivative: changed(session.apply(35, slot: Int32(idx)))
    case .table:
      if collapsed { toggleDrawer() }
      selectTab(0)
      openValueTable(curveIndex: idx, colorHex: state.color)
    case .conic(let command): runBoard(["action": "command", "text": "\(command)(\(state.name))"])
    case .autoMark: runBoard(["action":"teaching","index":idx,"autoMark":!state.autoMark])
    case .compassMode(let mode): runBoard(["action":"teaching","index":idx,"compassMode":mode])
    case .moveBeat(let target):
      guard directorBeats.indices.contains(target) else { return }
      runBoard(["action": "director_shift_item_beat", "key": key, "targetBeat": target])
    case .onlyCurrent: runBoard(["action": "director_toggle_only_current", "key": key])
    case .layer:
      runBoard(["action": "set_object_layer", "key": key, "layer": state.construction ? "formal" : "construction"])
    case .color(let hex): if state.color != hex { style("color", hex) }
    case .dash(let value):
      guard state.dash != value else { return }
      pause()
      style("dash", value)
    case .width(let value): if state.width != value { style("width", value) }
    case .label(let value):
      guard state.labelMode != value else { return }
      runBoard(["action": "label_mode", "key": key, "mode": value])
    case .rename: promptRename(key, current: state.name)
    case .visibility: style("hidden", !state.hidden)
    case .delete: deleteWithGuard(key)
    case .edit(let token): editExpression(token, id: nil)
    case .pin(let expr): pin(expr)
    case .plot(let token): plotMetric(token)
    case .multi:
      addingMetric.toggle()
      syncHUD()
    }
  }
}

extension NativeMathBoard {
  private func chooseMovie() {
    pause()
    let sheet = UIAlertController(title: "导出动画 · MP4", message: "60 fps · 保留当前纸张与网格设置", preferredStyle: .actionSheet)
    func add(_ title: String, _ range: BoardMovie.Range?) {
      let action = UIAlertAction(title: title, style: .default) { [weak self] _ in
        if let range { self?.exportMovie(range) }
      }
      action.isEnabled = range != nil
      sheet.addAction(action)
    }
    add("动点循环 1 圈", nodesState.indices.contains(driver) && nodesState[driver]["isDriver"] as? Bool == true ? .orbit(driver) : nil)
    let folds = nodesState.indices.filter { nodesState[$0]["foldAngle"] is Double }
    let index = folds.first { nodesState[$0]["id"] as? String == selectedKey } ?? folds.last
    add("当前折纸动画 · 0° → 180°", index.map(BoardMovie.Range.fold))
    add("导演分镜完整演播", directorBeats.isEmpty ? nil : .director(directorBeats.count))
    sheet.addAction(UIAlertAction(title: "取消", style: .cancel))
    sheet.popoverPresentationController?.sourceView = brandLogoBtn
    sheet.popoverPresentationController?.sourceRect = brandLogoBtn.bounds
    present(sheet, animated: true)
  }

  private func exportMovie(_ range: BoardMovie.Range) {
    guard let graph = session.snapshot(), let pipelines = plot.pipelines else { setHint("无法读取画板"); return }
    let job = BoardMovie(graph: graph, size: plot.bounds.size, center: plot.centerWorld,
      zoom: plot.zoom, theme: paperTheme, pipelines: pipelines, range: range)
    let id = UUID()
    exportID = id
    setHint("正在导出动画…")
    DispatchQueue.global(qos: .userInitiated).async { [weak self] in
      let result = Result { try job.write() }
      DispatchQueue.main.async {
        guard let self, self.exportID == id, self.view.window != nil else {
          if case .success(let url) = result { try? FileManager.default.removeItem(at: url) }
          return
        }
        switch result {
        case .failure(let error): self.setHint("动画导出失败 · " + error.localizedDescription)
        case .success(let url):
          let sheet = UIActivityViewController(activityItems: [url], applicationActivities: nil)
          sheet.popoverPresentationController?.sourceView = self.brandLogoBtn
          sheet.popoverPresentationController?.sourceRect = self.brandLogoBtn.bounds
          sheet.completionWithItemsHandler = { _,_,_,_ in try? FileManager.default.removeItem(at: url) }
          self.present(sheet, animated: true)
        }
      }
    }
  }
}
