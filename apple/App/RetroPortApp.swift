import AVFoundation
import GameController
import QuartzCore
import SwiftUI
import UIKit

@main
struct RetroPortApp: App {
    var body: some Scene {
        WindowGroup {
            PlayerHost().preferredColorScheme(.dark)
        }
    }
}

private struct PlayerHost: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> PlayerViewController { PlayerViewController() }
    func updateUIViewController(_ controller: PlayerViewController, context: Context) {}
}

private final class MetalView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    var surface: CAMetalLayer { layer as! CAMetalLayer }
    var sendPointer: ((UInt8, CGPoint) -> Void)?
    private weak var primaryTouch: UITouch?

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard primaryTouch == nil, let touch = touches.first else { return }
        primaryTouch = touch
        sendPointer?(0, touch.location(in: self))
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let touch = primaryTouch, touches.contains(touch) {
            sendPointer?(1, touch.location(in: self))
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let touch = primaryTouch, touches.contains(touch) {
            sendPointer?(2, touch.location(in: self))
            primaryTouch = nil
        }
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let touch = primaryTouch, touches.contains(touch) {
            sendPointer?(3, CGPoint(x: -1, y: -1))
            primaryTouch = nil
        }
    }
}

// Physical locations from retroport-controls. Rust maps them to the active ROM.
private enum Control: UInt16, Decodable {
    case south = 0, east = 1, west = 2, north = 3
    case leftShoulder = 4, rightShoulder = 5, select = 8, start = 9
    case up = 12, down = 13, left = 14, right = 15

    var bit: UInt16 { 1 << rawValue }
}

private struct GameInput: Decodable {
    struct Binding: Decodable {
        let control: Control
        let key: String
        let aliases: [String]
        let label: String?
    }

    let textInput: Bool
    let bindings: [Binding]
}

private final class PlayerViewController: UIViewController {
    private let video = MetalView()
    private let status = UILabel()
    private var player: UnsafeMutableRawPointer?
    private var audio: AudioPlayback?
    private var link: CADisplayLink?
    private var drawableSize = CGSize.zero
    private var touch: UInt16 = 0
    #if os(tvOS)
    private var remote: UInt16 = 0
    #endif
    private var taps: UInt16 = 0
    private var reportedFrame = false
    private var playing = false
    private let inputPanel = UIStackView()
    private var gameInput: GameInput?
    private weak var commandInput: UITextField?
    #if os(iOS)
    private var keyboardBindings: [String: Control] = [:]
    private var keyboard: UInt16 = 0
    #endif

    override var canBecomeFirstResponder: Bool { true }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = UIColor(red: 0.05, green: 0.08, blue: 0.07, alpha: 1)
        video.backgroundColor = .black
        video.surface.isOpaque = true
        video.layer.cornerRadius = 12
        video.clipsToBounds = true
        video.accessibilityLabel = "RetroPort game library and player"
        video.sendPointer = { [weak self] phase, point in
            if let player = self?.player {
                retroport_player_pointer(player, phase, Float(point.x), Float(point.y))
            }
        }
        status.font = .systemFont(ofSize: 16, weight: .medium)
        status.textColor = .secondaryLabel
        status.textAlignment = .center
        status.numberOfLines = 2
        status.text = "Starting RetroPort…"

        inputPanel.isHidden = true
        let items: [UIView] = [video, inputPanel, status]
        let notifications = NotificationCenter.default
        notifications.addObserver(self, selector: #selector(saveAndPause), name: UIApplication.willResignActiveNotification, object: nil)
        notifications.addObserver(self, selector: #selector(resume), name: UIApplication.didBecomeActiveNotification, object: nil)
        let layout = UIStackView(arrangedSubviews: items)
        layout.axis = .vertical
        layout.spacing = 14
        layout.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(layout)
        let safe = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            layout.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 22),
            layout.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -22),
            layout.topAnchor.constraint(equalTo: safe.topAnchor, constant: 12),
            layout.bottomAnchor.constraint(equalTo: safe.bottomAnchor, constant: -12),
            video.heightAnchor.constraint(greaterThanOrEqualToConstant: 100),
        ])
        for control in items where control !== video {
            control.setContentHuggingPriority(.required, for: .vertical)
            control.setContentCompressionResistancePriority(.required, for: .vertical)
        }
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        if commandInput == nil { becomeFirstResponder() }
        view.setNeedsLayout()
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        link?.invalidate()
        link = nil
        touch = 0
        taps = 0
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        let scale = view.window?.screen.scale ?? traitCollection.displayScale
        let width = UInt32((video.bounds.width * scale).rounded())
        let height = UInt32((video.bounds.height * scale).rounded())
        guard width > 0, height > 0, view.window != nil else { return }
        let size = CGSize(width: Int(width), height: Int(height))
        if let player {
            if size != drawableSize {
                retroport_player_resize(player, width, height, Float(scale))
            }
        } else {
            let surface = Unmanaged.passUnretained(video.surface).toOpaque()
            let data = dataDirectory()
            guard let created = data.path.withCString({
                retroport_player_create(surface, width, height, Float(scale), $0)
            }) else {
                status.text = "Couldn’t start the Metal player."
                return
            }
            player = created
            if let queue = retroport_player_audio(created) {
                audio = AudioPlayback(queue: queue)
            }
        }
        drawableSize = size
        if link == nil {
            let display = CADisplayLink(target: self, selector: #selector(draw(_:)))
            display.preferredFrameRateRange = CAFrameRateRange(minimum: 30, maximum: 60, preferred: 60)
            display.add(to: .main, forMode: .common)
            link = display
        }
    }

    private func dataDirectory() -> URL {
        let files = FileManager.default
        let support = files.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("RetroPort", isDirectory: true)
        #if os(tvOS)
        // tvOS permits large local save states in Caches, where the system can reclaim them.
        let cache = files.urls(for: .cachesDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("RetroPort", isDirectory: true)
        if files.fileExists(atPath: support.path), !files.fileExists(atPath: cache.path) {
            do { try files.copyItem(at: support, to: cache) }
            catch { NSLog("RetroPort: could not copy earlier local saves (%@).", error.localizedDescription) }
        }
        return cache
        #else
        return support
        #endif
    }

    @objc private func draw(_ display: CADisplayLink) {
        guard let player else { return }
        let physical = gamepad()
        #if os(tvOS)
        let bits = physical | remote
        #else
        let bits = physical | touch | keyboard
        #endif
        let result = retroport_player_tick(player, bits, taps, display.timestamp)
        taps = 0
        if result < 0 {
            link?.invalidate()
            link = nil
            status.isHidden = false
            status.text = "The Metal player stopped."
        } else {
            let gameScreen = result == 2
            if gameScreen != playing {
                playing = gameScreen
                updateGameInput(player)
                status.text = gameScreen ? gameHint : nil
                status.isHidden = status.text == nil
            }
            if !reportedFrame {
                reportedFrame = true
                if !playing { status.isHidden = true }
                NSLog("RetroPort: rendered the shared Rust library through wgpu.")
            }
        }
    }

    private var gameHint: String? {
        if gameInput?.textInput == true { return "Use the command field to play" }
        #if os(tvOS)
        return "D-pad moves · Gamepad buttons act · Back returns to library"
        #else
        return nil
        #endif
    }

    @objc private func saveAndPause() {
        if let player { retroport_player_save(player) }
        link?.isPaused = true
        taps = 0
        touch = 0
        #if os(iOS)
        keyboard = 0
        #else
        remote = 0
        #endif
    }

    @objc private func resume() {
        link?.isPaused = false
    }

    private func gamepad() -> UInt16 {
        let pad = GCController.current?.extendedGamepad
            ?? GCController.controllers().compactMap(\.extendedGamepad).first
        guard let pad else { return 0 }
        var bits: UInt16 = 0
        func read(_ control: Control, _ down: Bool) {
            if down { bits |= control.bit }
        }
        read(.south, pad.buttonA.isPressed)
        read(.east, pad.buttonB.isPressed)
        read(.west, pad.buttonX.isPressed)
        read(.north, pad.buttonY.isPressed)
        read(.select, pad.buttonOptions?.isPressed == true)
        read(.start, pad.buttonMenu.isPressed)
        read(.leftShoulder, pad.leftShoulder.isPressed)
        read(.rightShoulder, pad.rightShoulder.isPressed)
        read(.up, pad.dpad.up.isPressed || pad.leftThumbstick.yAxis.value > 0.4)
        read(.down, pad.dpad.down.isPressed || pad.leftThumbstick.yAxis.value < -0.4)
        read(.left, pad.dpad.left.isPressed || pad.leftThumbstick.xAxis.value < -0.4)
        read(.right, pad.dpad.right.isPressed || pad.leftThumbstick.xAxis.value > 0.4)
        return bits
    }

    #if os(iOS)
    private func keyControl(_ key: UIKeyboardHIDUsage) -> Control? {
        if playing {
            let code: String
            switch key {
            case .keyboardUpArrow: code = "ArrowUp"
            case .keyboardDownArrow: code = "ArrowDown"
            case .keyboardLeftArrow: code = "ArrowLeft"
            case .keyboardRightArrow: code = "ArrowRight"
            case .keyboardZ: code = "KeyZ"
            case .keyboardX: code = "KeyX"
            case .keyboardA: code = "KeyA"
            case .keyboardS: code = "KeyS"
            case .keyboardQ: code = "KeyQ"
            case .keyboardW: code = "KeyW"
            case .keyboardF1: code = "F1"
            case .keyboardReturnOrEnter, .keypadEnter: code = "Enter"
            case .keyboardLeftShift: code = "ShiftLeft"
            case .keyboardRightShift: code = "ShiftRight"
            default: return nil
            }
            return keyboardBindings[code]
        }
        switch key {
        case .keyboardUpArrow: return .up
        case .keyboardDownArrow: return .down
        case .keyboardLeftArrow: return .left
        case .keyboardRightArrow: return .right
        case .keyboardX: return .south
        case .keyboardZ: return .east
        case .keyboardReturnOrEnter, .keypadEnter: return .south
        default: return nil
        }
    }

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        var remaining = presses
        for press in presses {
            guard let key = press.key?.keyCode else { continue }
            if key == .keyboardEscape, playing, let player {
                retroport_player_back(player)
                remaining.remove(press)
            } else if let control = keyControl(key) {
                keyboard |= control.bit
                taps |= control.bit
                remaining.remove(press)
            }
        }
        if !remaining.isEmpty { super.pressesBegan(remaining, with: event) }
    }

    override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        for press in presses {
            if let key = press.key?.keyCode, let control = keyControl(key) { keyboard &= ~control.bit }
        }
        super.pressesEnded(presses, with: event)
    }

    override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        keyboard = 0
        super.pressesCancelled(presses, with: event)
    }
    #endif

    private func updateGameInput(_ player: UnsafeMutableRawPointer) {
        touch = 0
        #if os(iOS)
        keyboard = 0
        keyboardBindings.removeAll()
        #else
        remote = 0
        #endif
        commandInput?.resignFirstResponder()
        commandInput = nil
        inputPanel.isHidden = true
        for view in inputPanel.arrangedSubviews {
            inputPanel.removeArrangedSubview(view)
            view.removeFromSuperview()
        }
        guard playing,
              let layout = retroport_player_input_layout(player),
              let input = try? JSONDecoder().decode(GameInput.self, from: Data(String(cString: layout).utf8))
        else {
            gameInput = nil
            becomeFirstResponder()
            return
        }
        gameInput = input
        #if os(iOS)
        for binding in input.bindings {
            for key in [binding.key] + binding.aliases {
                keyboardBindings[key] = binding.control
            }
        }
        #endif
        if input.textInput {
            inputPanel.addArrangedSubview(commandField())
            inputPanel.isHidden = false
            #if os(tvOS)
            setNeedsFocusUpdate()
            #endif
        } else {
            #if os(iOS)
            inputPanel.addArrangedSubview(touchControls(input.bindings))
            inputPanel.isHidden = false
            #endif
        }
    }

    private func commandField() -> UIView {
        let field = UITextField()
        commandInput = field
        field.placeholder = "Type a command"
        field.accessibilityLabel = "Game command"
        field.borderStyle = .roundedRect
        field.autocapitalizationType = .none
        field.autocorrectionType = .no
        field.spellCheckingType = .no
        field.smartDashesType = .no
        field.keyboardType = .asciiCapable
        field.returnKeyType = .send
        let send = UIButton(type: .system)
        send.setTitle("Send", for: .normal)
        let submit: UIActionHandler = { [weak self, weak field] _ in
            guard let self, let field, let player = self.player else { return }
            let accepted = (field.text ?? "").withCString { retroport_player_command(player, $0) }
            self.status.text = accepted
                ? self.gameHint
                : "Wait for the previous command, or try a shorter command using letters and numbers."
            if accepted { field.text = nil }
        }
        send.addAction(UIAction(handler: submit), for: .primaryActionTriggered)
        field.addAction(UIAction(handler: submit), for: .editingDidEndOnExit)
        let row = UIStackView(arrangedSubviews: [field, send])
        row.spacing = 10
        row.heightAnchor.constraint(greaterThanOrEqualToConstant: 42).isActive = true
        send.setContentHuggingPriority(.required, for: .horizontal)
        return row
    }

    #if os(iOS)
    private func touchControls(_ bindings: [GameInput.Binding]) -> UIView {
        let compact = traitCollection.horizontalSizeClass == .compact
        let keySize: CGFloat = compact ? 44 : 52
        let deckColor = UIColor(red: 0.08, green: 0.12, blue: 0.11, alpha: 1)
        let edgeColor = UIColor(red: 0.21, green: 0.30, blue: 0.25, alpha: 1)
        let keyColor = UIColor(red: 0.17, green: 0.24, blue: 0.21, alpha: 1)
        let green = UIColor(red: 0.76, green: 0.96, blue: 0.56, alpha: 1)
        let labels = Dictionary(uniqueKeysWithValues: bindings.compactMap { binding in
            binding.label.map { (binding.control, $0) }
        })

        func button(_ control: Control, arrow: String? = nil, name: String? = nil) -> UIButton? {
            guard let title = labels[control] else { return nil }
            let face = [.south, .east, .west, .north].contains(control)
            let accent = control == .south || control == .east || title == "Fire"
            var style = UIButton.Configuration.filled()
            style.cornerStyle = arrow == nil ? .capsule : .medium
            style.baseBackgroundColor = accent ? green : keyColor
            style.baseForegroundColor = accent ? deckColor : .white
            style.background.strokeColor = accent ? green : edgeColor
            style.background.strokeWidth = 1
            style.contentInsets = NSDirectionalEdgeInsets(top: 0, leading: 9, bottom: 0, trailing: 9)
            if let arrow {
                style.image = UIImage(systemName: arrow, withConfiguration: UIImage.SymbolConfiguration(pointSize: 15, weight: .bold))
            } else {
                var text = AttributedString(title)
                text.font = .systemFont(ofSize: face ? 17 : 13, weight: .semibold)
                style.attributedTitle = text
            }
            let button = UIButton(configuration: style)
            button.accessibilityLabel = name ?? title
            button.isExclusiveTouch = false
            let size = face ? keySize + (compact ? 4 : 8) : keySize
            button.heightAnchor.constraint(equalToConstant: face || arrow != nil ? size : 44).isActive = true
            if arrow != nil || (face && title.count == 1) {
                button.widthAnchor.constraint(equalToConstant: size).isActive = true
            } else {
                button.widthAnchor.constraint(greaterThanOrEqualToConstant: size).isActive = true
            }
            button.addAction(UIAction { [weak self] _ in
                self?.touch |= control.bit
                self?.taps |= control.bit
            }, for: [.touchDown, .touchDragEnter])
            button.addAction(UIAction { [weak self] _ in
                self?.touch &= ~control.bit
            }, for: [.touchUpInside, .touchUpOutside, .touchDragExit, .touchCancel])
            return button
        }

        func row(_ views: [UIView], gap: CGFloat = 8) -> UIStackView {
            let row = UIStackView(arrangedSubviews: views)
            row.spacing = gap
            row.alignment = .center
            return row
        }

        func column(_ views: [UIView], gap: CGFloat = 8) -> UIStackView {
            let column = UIStackView(arrangedSubviews: views)
            column.axis = .vertical
            column.spacing = gap
            column.alignment = .center
            return column
        }

        let hub = UIView()
        hub.widthAnchor.constraint(equalToConstant: keySize).isActive = true
        hub.heightAnchor.constraint(equalToConstant: keySize).isActive = true
        let dot = UIView()
        dot.backgroundColor = edgeColor
        dot.layer.cornerRadius = 5
        dot.translatesAutoresizingMaskIntoConstraints = false
        hub.addSubview(dot)
        NSLayoutConstraint.activate([
            dot.centerXAnchor.constraint(equalTo: hub.centerXAnchor),
            dot.centerYAnchor.constraint(equalTo: hub.centerYAnchor),
            dot.widthAnchor.constraint(equalToConstant: 10),
            dot.heightAnchor.constraint(equalTo: dot.widthAnchor),
        ])
        let movement = column([
            button(.up, arrow: "chevron.up", name: "Up"),
            row([button(.left, arrow: "chevron.left", name: "Left"), hub,
                 button(.right, arrow: "chevron.right", name: "Right")].compactMap { $0 }, gap: 3),
            button(.down, arrow: "chevron.down", name: "Down"),
        ].compactMap { $0 }, gap: 3)
        movement.isLayoutMarginsRelativeArrangement = true
        let padInset: CGFloat = compact ? 2 : 5
        movement.directionalLayoutMargins = NSDirectionalEdgeInsets(top: padInset, leading: padInset, bottom: padInset, trailing: padInset)
        movement.backgroundColor = UIColor(red: 0.05, green: 0.08, blue: 0.07, alpha: 1)
        movement.layer.cornerRadius = 24

        let actionRows: [[Control]] = [
            [.leftShoulder, .rightShoulder], [.west, .north], [.east, .south], [.select, .start],
        ]
        let actions = column(actionRows.compactMap { controls in
            let buttons = controls.compactMap { button($0) }
            return buttons.isEmpty ? nil : row(buttons)
        })
        let deck = row([movement, actions], gap: compact ? 6 : 10)
        deck.distribution = .equalSpacing
        deck.isLayoutMarginsRelativeArrangement = true
        let deckInset: CGFloat = compact ? 6 : 12
        deck.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 10, leading: deckInset, bottom: 10, trailing: deckInset)
        deck.backgroundColor = deckColor
        deck.layer.cornerRadius = 24
        deck.layer.borderWidth = 1
        deck.layer.borderColor = edgeColor.cgColor

        let container = UIView()
        deck.translatesAutoresizingMaskIntoConstraints = false
        container.addSubview(deck)
        let fill = deck.widthAnchor.constraint(equalTo: container.widthAnchor)
        fill.priority = .defaultHigh
        NSLayoutConstraint.activate([
            fill,
            deck.widthAnchor.constraint(lessThanOrEqualToConstant: 520),
            deck.centerXAnchor.constraint(equalTo: container.centerXAnchor),
            deck.topAnchor.constraint(equalTo: container.topAnchor),
            deck.bottomAnchor.constraint(equalTo: container.bottomAnchor),
        ])
        return container
    }
    #endif

    #if os(tvOS)
    override var preferredFocusEnvironments: [UIFocusEnvironment] {
        if let commandInput { return [commandInput] }
        return super.preferredFocusEnvironments
    }

    private func remoteControl(_ type: UIPress.PressType) -> Control? {
        // Let the native focus engine navigate and open the on-screen keyboard.
        if commandInput != nil { return nil }
        switch type {
        case .upArrow: return .up
        case .downArrow: return .down
        case .leftArrow: return .left
        case .rightArrow: return .right
        case .select: return .south
        case .playPause: return playing ? .start : nil
        default: return nil
        }
    }

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        var remaining = presses
        for press in presses {
            if press.type == .menu, playing, commandInput?.isFirstResponder != true, let player {
                retroport_player_back(player)
                remaining.remove(press)
                continue
            }
            guard let control = remoteControl(press.type) else { continue }
            remote |= control.bit
            taps |= control.bit
            remaining.remove(press)
        }
        if !remaining.isEmpty { super.pressesBegan(remaining, with: event) }
    }

    override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        for press in presses {
            if let control = remoteControl(press.type) { remote &= ~control.bit }
        }
        super.pressesEnded(presses.filter { remoteControl($0.type) == nil }, with: event)
    }

    override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        remote = 0
        super.pressesCancelled(presses, with: event)
    }
    #endif

    deinit {
        link?.invalidate()
        audio?.stop()
        if let player { retroport_player_destroy(player) }
    }
}

// The queue is a retained Rust Arc with a thread-safe audio buffer.
private final class Samples: @unchecked Sendable {
    let queue: UnsafeRawPointer
    init(_ queue: UnsafeRawPointer) { self.queue = queue }
    deinit { retroport_audio_release(queue) }
}

private final class AudioPlayback {
    private let engine = AVAudioEngine()

    init(queue: UnsafeRawPointer) {
        let samples = Samples(queue)
        guard let format = AVAudioFormat(standardFormatWithSampleRate: 48_000, channels: 2) else { return }
        let source = AVAudioSourceNode(format: format) { _, _, frames, list in
            let buffers = UnsafeMutableAudioBufferListPointer(list)
            guard buffers.count == 2,
                  let left = buffers[0].mData?.assumingMemoryBound(to: Float.self),
                  let right = buffers[1].mData?.assumingMemoryBound(to: Float.self) else { return -50 }
            retroport_audio_fill(samples.queue, left, right, Int(frames))
            return noErr
        }
        do {
            try AVAudioSession.sharedInstance().setCategory(.ambient)
            engine.attach(source)
            engine.connect(source, to: engine.mainMixerNode, format: format)
            try engine.start()
        } catch {
            NSLog("RetroPort: audio unavailable (%@).", error.localizedDescription)
        }
    }

    func stop() { engine.stop() }
}
