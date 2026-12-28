import AppKit
import Carbon.HIToolbox
import SwiftUI

/// Asks which terminal `limita` opens in, in the look of the dashboard. Shown the first
/// time, and again when the chosen app is gone.
struct TerminalPicker: View {
    let store: LimitsStore
    let model: TerminalPickerModel
    let onChoose: (TerminalApp) -> Void
    let onClose: () -> Void

    static let width: CGFloat = 320

    var body: some View {
        VStack(spacing: 0) {
            header
            Rectangle().fill(Color.white.opacity(0.08))
                .frame(height: 1)
                .padding(.horizontal, ExpandedView.headerPadding)
            VStack(alignment: .leading, spacing: 8) {
                if let problem = store.terminal.problem {
                    Text(problem)
                        .font(.app(DashboardStyle.valueSize))
                        .foregroundStyle(.orange)
                        .fixedSize(horizontal: false, vertical: true)
                }
                ForEach(Array(store.terminal.apps.enumerated()), id: \.element.id) { index, app in
                    row(app, at: index)
                }
                Text("LIMITA REMEMBERS YOUR CHOICE. CHANGE IT IN SETTINGS → PROVIDERS.")
                    .caption(faint: true)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.top, 4)
            }
            .padding(.horizontal, ExpandedView.headerPadding)
            .padding(.vertical, 14)
        }
        .frame(width: Self.width)
        .fixedSize(horizontal: false, vertical: true)
        .foregroundStyle(.white)
        .dashboardSurface(isSnowing: store.showsHolidayDecor)
        // The window hands the keys to the model, so nothing in here needs the focus.
        .focusEffectDisabled()
    }

    private var header: some View {
        HStack(spacing: ExpandedView.headerSpacing) {
            AppTitle(caption: "OPEN IN WHICH TERMINAL?")
            Spacer(minLength: 0)
            Button(action: onClose) {
                ZStack {
                    Circle().fill(Color.white.opacity(0.08))
                    Image(systemName: "xmark").font(.system(size: 10, weight: .bold))
                }
                .frame(width: ExpandedView.headerButtonSize, height: ExpandedView.headerButtonSize)
                .contentShape(Circle())
            }
            .buttonStyle(.plain)
            .help("Close (Esc)")
            .accessibilityLabel("Close")
        }
        .padding(.horizontal, ExpandedView.headerPadding)
        .padding(.vertical, 10)
    }

    private func row(_ app: TerminalApp, at index: Int) -> some View {
        let isSelected = index == model.selection
        return Button { onChoose(app) } label: {
            DashboardRow(title: app.name, symbol: "chevron.right", isHighlighted: isSelected) {
                Image(nsImage: NSWorkspace.shared.icon(forFile: app.url.path))
                    .resizable()
                    .frame(width: 26, height: 26)
            }
        }
        .buttonStyle(.plain)
        .onHover { if $0 { model.selection = index } }
        .accessibilityLabel("Open in \(app.name)")
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }
}

/// The row that Return opens; the pointer moves it too, as in a menu.
@Observable
@MainActor
final class TerminalPickerModel {
    var selection = 0

    enum Key: Equatable {
        case next, previous, open, close

        static func resolve(key: UInt16, modifiers: NSEvent.ModifierFlags) -> Self? {
            let flags = modifiers.intersection([.control, .command, .option, .shift])
            switch Int(key) {
            case kVK_DownArrow where flags.isEmpty, kVK_Tab where flags.isEmpty: return .next
            case kVK_UpArrow where flags.isEmpty, kVK_Tab where flags == .shift: return .previous
            case kVK_Return where flags.isEmpty, kVK_ANSI_KeypadEnter where flags.isEmpty, kVK_Space where flags.isEmpty: return .open
            case kVK_Escape where flags.isEmpty, kVK_ANSI_W where flags == .command: return .close
            default: return nil
            }
        }
    }

    func move(_ step: Int, among count: Int) {
        guard count > 0 else { return }
        selection = (selection + step + count) % count
    }
}

@MainActor
final class TerminalPickerController {
    private let store: LimitsStore
    private let model = TerminalPickerModel()
    private var panel: TerminalPickerPanel?

    init(store: LimitsStore) {
        self.store = store
    }

    func show() {
        model.selection = 0
        let panel = panel ?? makePanel()
        self.panel = panel
        let isOpening = !panel.isVisible

        let content = NSHostingView(rootView: TerminalPicker(
            store: store, model: model,
            onChoose: { [weak self] in self?.choose($0) },
            onClose: { [weak self] in self?.close() }
        ))
        panel.contentView = content
        panel.setContentSize(content.fittingSize)
        if isOpening {
            let cursor = NSEvent.mouseLocation
            let screen = NSScreen.screens.first { NSMouseInRect(cursor, $0.frame, false) } ?? NSScreen.main
            if let area = screen?.visibleFrame {
                panel.setFrameOrigin(CGPoint(x: area.midX - panel.frame.width / 2, y: area.midY - panel.frame.height / 2))
            }
            panel.alphaValue = 0
        }

        // An accessory app has no Dock icon, so the window is brought to the front itself.
        NSApp.activate(ignoringOtherApps: true)
        panel.makeKeyAndOrderFront(nil)
        NSAnimationContext.runAnimationGroup { context in
            context.duration = 0.18
            panel.animator().alphaValue = 1
        }
        panel.invalidateShadow()
    }

    private func close() {
        panel?.orderOut(nil)
    }

    private func choose(_ app: TerminalApp) {
        close()
        store.terminal.choose(app)
    }

    private func press(_ key: TerminalPickerModel.Key) {
        let apps = store.terminal.apps
        switch key {
        case .next: model.move(1, among: apps.count)
        case .previous: model.move(-1, among: apps.count)
        case .open: if apps.indices.contains(model.selection) { choose(apps[model.selection]) }
        case .close: close()
        }
    }

    private func makePanel() -> TerminalPickerPanel {
        let panel = TerminalPickerPanel(contentRect: .zero, styleMask: [.borderless], backing: .buffered, defer: false)
        panel.title = "Open Limita in"
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.isMovableByWindowBackground = true
        panel.isReleasedWhenClosed = false
        panel.hidesOnDeactivate = false
        // As high as a dashboard that floats, which would otherwise cover it.
        panel.level = .statusBar
        panel.collectionBehavior = [.moveToActiveSpace, .fullScreenAuxiliary]
        panel.onKey = { [weak self] in self?.press($0) }
        return panel
    }
}

private final class TerminalPickerPanel: NSPanel {
    var onKey: ((TerminalPickerModel.Key) -> Void)?

    // A window without a title bar refuses the keyboard unless told otherwise.
    override var canBecomeKey: Bool { true }

    override func sendEvent(_ event: NSEvent) {
        if event.type == .keyDown, handle(event) { return }
        super.sendEvent(event)
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        handle(event) || super.performKeyEquivalent(with: event)
    }

    private func handle(_ event: NSEvent) -> Bool {
        guard let key = TerminalPickerModel.Key.resolve(key: event.keyCode, modifiers: event.modifierFlags) else { return false }
        onKey?(key)
        return true
    }
}
