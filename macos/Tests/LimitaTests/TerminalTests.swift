import AppKit
import Carbon.HIToolbox
import XCTest
@testable import Limita

final class TerminalTests: XCTestCase {
    private var folder: URL!

    override func setUpWithError() throws {
        folder = FileManager.default.temporaryDirectory.appendingPathComponent("limita-terminal-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    }

    override func tearDownWithError() throws {
        try FileManager.default.removeItem(at: folder)
    }

    /// An app that says it can open programs in `role`, or says nothing.
    private func app(_ name: String, _ id: String, role: String? = "Shell", in path: String = "") throws -> URL {
        let url = folder.appendingPathComponent(path).appendingPathComponent("\(name).app")
        let contents = url.appendingPathComponent("Contents")
        try FileManager.default.createDirectory(at: contents, withIntermediateDirectories: true)
        var info: [String: Any] = ["CFBundleIdentifier": id, "CFBundleName": "Inner \(name)", "CFBundlePackageType": "APPL"]
        if let role {
            info["CFBundleDocumentTypes"] = [
                ["CFBundleTypeRole": "Editor", "CFBundleTypeExtensions": ["command", "sh"]],
                ["CFBundleTypeRole": role, "LSItemContentTypes": ["public.unix-executable"]],
            ]
        }
        try PropertyListSerialization.data(fromPropertyList: info, format: .xml, options: 0)
            .write(to: contents.appendingPathComponent("Info.plist"))
        return url
    }

    func testListHoldsOnlyTerminalsWithMacOSOneLast() throws {
        let apps = try TerminalApp.sorted([
            app("Terminal", TerminalApp.macOS),
            app("Zed", "dev.zed.Zed", role: "Editor"),
            app("rio", "com.raphaelamorim.rio"),
            app("Old", "com.googlecode.iterm2", in: ".Trash"),
            app("iTerm", "com.googlecode.iterm2"),
            app("iTerm copy", "com.googlecode.iterm2"),
            app("Notes", "com.example.notes", role: nil),
            app("Alacritty", TerminalApp.alacritty, role: nil),
            app("cmux", "com.cmuxterm.app"),
            app("Ghostty", "com.mitchellh.ghostty"),
            folder.appendingPathComponent("Missing.app"),
        ])
        XCTAssertEqual(apps.map(\.name), ["Ghostty", "iTerm", "Alacritty", "cmux", "rio", "Terminal"])
        XCTAssertEqual(apps.filter { !$0.opensPrograms }.map(\.name), ["Alacritty"])
    }

    @MainActor
    private final class Fixture {
        let settings: ServiceSettings
        var apps: [TerminalApp]
        var fails = false
        private(set) var runs: [String] = []
        private(set) var questions = 0

        init(_ apps: [TerminalApp], settings: ServiceSettings) {
            self.apps = apps
            self.settings = settings
        }

        func launcher() -> TerminalLauncher {
            let program = URL(fileURLWithPath: "/limita")
            let launcher = TerminalLauncher(settings: settings, program: { program }, find: { [unowned self] _ in
                MainActor.assumeIsolated { self.apps }
            }, run: { [unowned self] app, opened in
                try await MainActor.run {
                    XCTAssertEqual(opened, program)
                    if self.fails { throw CocoaError(.fileNoSuchFile) }
                    self.runs.append(app.name)
                }
            })
            launcher.onAsk = { [unowned self] in questions += 1 }
            return launcher
        }

        func settle() async throws { try await Task.sleep(for: .milliseconds(50)) }
    }

    @MainActor
    private func fixture(_ apps: [TerminalApp]) -> Fixture {
        let name = "limita-terminal-\(UUID().uuidString)"
        addTeardownBlock { UserDefaults().removePersistentDomain(forName: name) }
        return Fixture(apps, settings: ServiceSettings(defaults: UserDefaults(suiteName: name)!))
    }

    @MainActor
    func testAsksOnceAndRemembersTheApp() async throws {
        let apps = try TerminalApp.sorted([app("iTerm", "com.googlecode.iterm2"), app("Terminal", TerminalApp.macOS)])
        let fixture = fixture(apps)
        let launcher = fixture.launcher()
        XCTAssertEqual(launcher.title, "Open in Terminal")
        launcher.reload()
        XCTAssertEqual(launcher.title, "Open in Terminal…")

        launcher.open()
        try await fixture.settle()
        XCTAssertEqual(fixture.questions, 1)
        XCTAssertEqual(fixture.runs, [], "nothing opens before the answer")
        XCTAssertNil(launcher.problem)

        launcher.choose(apps[0])
        launcher.open()
        try await fixture.settle()
        XCTAssertEqual(fixture.runs, ["iTerm", "iTerm"])
        XCTAssertEqual(fixture.questions, 1)

        let next = fixture.launcher()
        next.open()
        try await fixture.settle()
        XCTAssertEqual(fixture.runs.count, 3, "after a restart too")
        XCTAssertEqual(next.title, "Open in iTerm")

        next.chosenID = nil
        next.open()
        XCTAssertEqual(fixture.questions, 2, "Settings can bring the question back")
    }

    @MainActor
    func testAsksAgainWhenTheAppIsGoneOrDoesNotOpen() async throws {
        let apps = try TerminalApp.sorted([
            app("Ghostty", "com.mitchellh.ghostty"), app("iTerm", "com.googlecode.iterm2"), app("Terminal", TerminalApp.macOS),
        ])
        let fixture = fixture(apps)
        let launcher = fixture.launcher()
        launcher.choose(apps[0])
        try await fixture.settle()

        fixture.apps.removeFirst()
        launcher.open()
        try await fixture.settle()
        XCTAssertEqual(fixture.questions, 1)
        XCTAssertEqual(launcher.problem, "The app you chose is no longer installed.")
        XCTAssertEqual(fixture.runs, ["Ghostty"])

        fixture.fails = true
        launcher.choose(apps[1])
        try await fixture.settle()
        XCTAssertEqual(fixture.questions, 2)
        XCTAssertEqual(launcher.problem, "iTerm did not open. Choose another app.")
        XCTAssertNil(fixture.settings.terminalApp)

        fixture.fails = false
        launcher.choose(apps[2])
        try await fixture.settle()
        XCTAssertNil(launcher.problem)
        XCTAssertEqual(fixture.runs, ["Ghostty", "Terminal"])
    }

    @MainActor
    func testASingleTerminalOpensWithoutAQuestion() async throws {
        let fixture = try fixture(TerminalApp.sorted([app("Terminal", TerminalApp.macOS)]))
        let launcher = fixture.launcher()
        launcher.open()
        try await fixture.settle()
        XCTAssertEqual(fixture.runs, ["Terminal"])
        XCTAssertEqual(fixture.questions, 0)
        XCTAssertNil(fixture.settings.terminalApp, "another one installed later still gets the question")
    }

    @MainActor
    func testPickerKeys() {
        typealias Key = TerminalPickerModel.Key
        XCTAssertEqual(Key.resolve(key: UInt16(kVK_DownArrow), modifiers: [.function, .numericPad]), .next)
        XCTAssertEqual(Key.resolve(key: UInt16(kVK_Tab), modifiers: .shift), .previous)
        XCTAssertEqual(Key.resolve(key: UInt16(kVK_Return), modifiers: []), .open)
        XCTAssertEqual(Key.resolve(key: UInt16(kVK_Escape), modifiers: []), .close)
        XCTAssertEqual(Key.resolve(key: UInt16(kVK_ANSI_W), modifiers: .command), .close)
        XCTAssertNil(Key.resolve(key: UInt16(kVK_ANSI_W), modifiers: []))
        XCTAssertNil(Key.resolve(key: UInt16(kVK_Return), modifiers: .command))

        let model = TerminalPickerModel()
        model.move(-1, among: 3)
        XCTAssertEqual(model.selection, 2)
        model.move(1, among: 3)
        XCTAssertEqual(model.selection, 0)
        model.move(1, among: 0)
        XCTAssertEqual(model.selection, 0)
    }
}
