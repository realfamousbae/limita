import AppKit
import Observation

/// An app that can run the `limita` command in a window of its own.
struct TerminalApp: Identifiable, Equatable, Sendable {
    /// The bundle identifier: the choice holds when the app moves or updates.
    let id: String
    let name: String
    let url: URL
    /// Runs a program it is asked to open, like a double click in Finder does.
    let opensPrograms: Bool

    static let macOS = "com.apple.Terminal"
    /// Has the `-e` option instead.
    static let alacritty = "org.alacritty"
    private static let popular = [
        "com.mitchellh.ghostty", "com.googlecode.iterm2", "dev.warp.Warp-Stable",
        "net.kovidgoyal.kitty", "com.github.wez.wezterm", alacritty,
    ]

    /// `nil` for an app that cannot run programs, such as an editor that would show the
    /// file's bytes.
    init?(url: URL) {
        // A fresh bundle: `Bundle(url:)` keeps what an app said before its update.
        guard let info = CFBundleCopyInfoDictionaryInDirectory(url as CFURL) as? [String: Any],
              let id = info["CFBundleIdentifier"] as? String else { return nil }
        let types = info["CFBundleDocumentTypes"] as? [[String: Any]] ?? []
        opensPrograms = types.contains {
            $0["CFBundleTypeRole"] as? String == "Shell"
                && ($0["LSItemContentTypes"] as? [String])?.contains("public.unix-executable") == true
        }
        guard opensPrograms || id == Self.alacritty else { return nil }
        self.id = id
        // As Finder shows it; iTerm calls itself iTerm2 inside.
        name = url.deletingPathExtension().lastPathComponent
        self.url = url
    }

    /// Popular ones first, then the others by name, and macOS's own Terminal last.
    static func sorted(_ urls: [URL]) -> [TerminalApp] {
        var seen = Set<String>()
        // macOS lists the copy it prefers first.
        let apps = urls.filter { !$0.pathComponents.contains(".Trash") }
            .compactMap(TerminalApp.init(url:))
            .filter { seen.insert($0.id).inserted }
        func place(_ app: TerminalApp) -> Int {
            app.id == macOS ? .max : popular.firstIndex(of: app.id) ?? popular.count
        }
        return apps.sorted {
            let places = (place($0), place($1))
            if places.0 != places.1 { return places.0 < places.1 }
            return $0.name.localizedStandardCompare($1.name) == .orderedAscending
        }
    }

    static func installed(for program: URL) -> [TerminalApp] {
        let workspace = NSWorkspace.shared
        let byID = [alacritty, macOS].compactMap(workspace.urlForApplication(withBundleIdentifier:))
        return sorted(workspace.urlsForApplications(toOpen: program) + byID)
    }

    func run(_ program: URL) async throws {
        let configuration = NSWorkspace.OpenConfiguration()
        if opensPrograms {
            _ = try await NSWorkspace.shared.open([program], withApplicationAt: url, configuration: configuration)
        } else {
            configuration.arguments = ["-e", program.path]
            configuration.createsNewApplicationInstance = true
            _ = try await NSWorkspace.shared.openApplication(at: url, configuration: configuration)
        }
    }
}

/// Opens the `limita` command in the terminal the user chose, and has them asked while
/// there is no choice yet.
@Observable
@MainActor
final class TerminalLauncher {
    /// What is installed, as of the last `reload`.
    private(set) var apps: [TerminalApp] = []
    /// Saved. `nil` asks at the next opening.
    var chosenID: String? {
        didSet { if chosenID != oldValue { settings.terminalApp = chosenID } }
    }
    /// Why the question comes up again.
    private(set) var problem: String?
    /// Shows the question. Set by the app delegate.
    @ObservationIgnored var onAsk: (() -> Void)?

    @ObservationIgnored private let settings: ServiceSettings
    @ObservationIgnored private let program: () -> URL?
    @ObservationIgnored private let find: (URL) -> [TerminalApp]
    @ObservationIgnored private let run: (TerminalApp, URL) async throws -> Void

    init(
        settings: ServiceSettings = ServiceSettings(),
        program: @escaping () -> URL? = GitRecapClient().findExecutable,
        find: @escaping (URL) -> [TerminalApp] = TerminalApp.installed,
        run: @escaping (TerminalApp, URL) async throws -> Void = { try await $0.run($1) }
    ) {
        self.settings = settings
        self.program = program
        self.find = find
        self.run = run
        chosenID = settings.terminalApp
    }

    /// The chosen one if it is still installed, or the only one there is.
    var app: TerminalApp? {
        apps.first { $0.id == chosenID } ?? (apps.count == 1 ? apps[0] : nil)
    }

    /// "Open in iTerm", or "Open in Terminal…" while that asks first.
    var title: String {
        if let app { return "Open in \(app.name)" }
        return apps.isEmpty ? "Open in Terminal" : "Open in Terminal…"
    }

    func reload() {
        let found = program().map(find) ?? []
        if found != apps { apps = found }
    }

    func open() {
        reload()
        if let app {
            open(in: app)
        } else if !apps.isEmpty {
            problem = chosenID == nil ? nil : "The app you chose is no longer installed."
            onAsk?()
        }
    }

    /// The answer to the question.
    func choose(_ app: TerminalApp) {
        chosenID = app.id
        open(in: app)
    }

    private func open(in app: TerminalApp) {
        guard let program = program() else { return }
        problem = nil
        Task {
            do {
                try await run(app, program)
            } catch {
                chosenID = nil
                problem = "\(app.name) did not open. Choose another app."
                onAsk?()
            }
        }
    }
}
