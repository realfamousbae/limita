import XCTest
@testable import Limita

final class GitTests: XCTestCase {
    private let utc = TimeZone(identifier: "UTC")!

    private func temporaryDirectory() throws -> URL {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("limita-git-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: url) }
        return url
    }

    /// A client whose CLI is a shell script.
    private func client(_ script: String, timeout: TimeInterval = 20) throws -> GitRecapClient {
        let url = try temporaryDirectory().appendingPathComponent("limita")
        try Data("#!/bin/sh\n\(script)\n".utf8).write(to: url)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: url.path)
        return GitRecapClient(timeout: timeout, findExecutable: { url })
    }

    private func defaults() -> UserDefaults {
        let name = "limita-git-\(UUID().uuidString)"
        addTeardownBlock { UserDefaults().removePersistentDomain(forName: name) }
        return UserDefaults(suiteName: name)!
    }

    private static let answer = #"{"version":1,"generatedAt":"2026-12-28T11:00:00Z","partial":false,"days":{"2026-12-28":{"commits":7,"added":420,"deleted":95}},"projects":[{"id":3,"name":"app","days":{"2026-12-28":{"commits":7,"added":420,"deleted":95}}}],"directories":[3,null]}"#

    func testClientSendsFoldersAndReadsTheAnswer() throws {
        let log = try temporaryDirectory().appendingPathComponent("request")
        let client = try client("[ \"$*\" = 'export --json' ] || exit 9\ncat > '\(log.path)'\necho '\(Self.answer)'")
        let summary = try client.fetch(directories: ["/a", "/b"])
        XCTAssertEqual(summary.days["2026-12-28"], GitDay(commits: 7, added: 420, deleted: 95))
        XCTAssertEqual(summary.projects.map(\.name), ["app"])
        XCTAssertEqual(summary.directories, [3, nil])
        XCTAssertEqual(try JSONDecoder().decode([String: [String]].self, from: Data(contentsOf: log)), ["directories": ["/a", "/b"]])
    }

    func testClientTellsFailuresApart() throws {
        func problem(_ script: String, timeout: TimeInterval = 20) throws -> GitProblem? {
            do {
                _ = try client(script, timeout: timeout).fetch(directories: [String](repeating: "/folder", count: 20_000))
                return nil
            } catch { return error as? GitProblem }
        }
        XCTAssertEqual(try problem("exit 2"), .failed)
        XCTAssertEqual(try problem("cat > /dev/null; exit 3"), .notConfigured)
        XCTAssertEqual(try problem("cat > /dev/null; exit 4"), .busy)
        XCTAssertEqual(try problem("exit 1"), .failed)
        XCTAssertEqual(try problem("cat > /dev/null; echo nonsense"), .failed)
        XCTAssertEqual(try problem("cat > /dev/null; echo '{\"version\":2}'"), .failed)
        XCTAssertEqual(try problem("cat > /dev/null; echo '\(Self.answer)'"), .failed, "an answer for other folders")
        XCTAssertEqual(try problem("exec sleep 30", timeout: 0.3), .timedOut)
        XCTAssertThrowsError(try GitRecapClient(findExecutable: { nil }).fetch(directories: [])) {
            XCTAssertEqual($0 as? GitProblem, .notInstalled)
        }
    }

    func testReportCountsThePeriodAndMatchesTokensToProjects() throws {
        func day(_ commits: Int) -> GitDay { GitDay(commits: commits, added: commits * 10, deleted: commits) }
        let days = ["2026-12-27": day(2), "2026-12-26": day(1), "2026-12-24": day(4), "2026-10-01": day(50)]
        let summary = GitSummary(
            version: 1, generatedAt: Date(), partial: false, days: days,
            projects: [
                .init(id: 0, name: "app", days: ["2026-12-27": day(2), "2026-12-24": day(4)]),
                .init(id: 1, name: "site", days: ["2026-12-26": day(1)]),
                .init(id: 2, name: "tokens-only", days: [:]),
                .init(id: 3, name: "old", days: ["2026-10-01": day(50)]),
            ],
            directories: [0, 0, 2, nil]
        )
        let tokens = [
            "/app": ["2026-12-27": 100, "2026-10-01": 9], "/app/src": ["2026-12-26": 20],
            "/t": ["2026-12-27": 5], "/tmp": ["2026-12-27": 7], "/new": ["2026-12-27": 1],
        ]
        // The 23rd has no logs left; an unsaved day must not make the total smaller than its parts.
        let saved = ["2026-12-27": 113, "2026-12-26": 20, "2026-12-23": 40, "2026-10-01": 1]
        func report(_ keys: [DayKey]) -> GitReport {
            GitReport(summary: summary, requested: ["/app", "/app/src", "/t", "/tmp"], tokens: tokens, tokensByDay: saved, period: keys)
        }
        let period = report((22...28).map { "2026-12-\($0)" })
        XCTAssertEqual(period.total, day(7))
        XCTAssertEqual(period.activeDays, 3)
        XCTAssertEqual(period.bestStreak, 2, "the 25th breaks the run")
        XCTAssertEqual(period.activeProjects, 2)
        XCTAssertEqual(period.projects.map(\.name), ["app", "site", "tokens-only"])
        XCTAssertEqual(period.projects.map(\.tokens), [120, 0, 5])
        XCTAssertEqual(period.otherTokens, 8, "a folder without a project, and one not asked about yet")
        XCTAssertEqual(period.hiddenProjects, 0)
        XCTAssertEqual(period.unattributedTokens, 40)
        XCTAssertEqual(period.totalTokens, 173)
        XCTAssertEqual(period.projects.map(\.tokens).reduce(0, +) + period.otherTokens + period.unattributedTokens, period.totalTokens)
        XCTAssertEqual(report(["2026-10-01"]).totalTokens, 9)

        let one = report(["2026-12-27"])
        XCTAssertEqual(one.total, day(2))
        XCTAssertEqual(one.activeProjects, 1)
        XCTAssertEqual(one.projects.map(\.name), ["app", "tokens-only"])
        XCTAssertEqual(one.projects.map(\.tokens), [100, 5])

        let idle = report(["2026-12-25"])
        XCTAssertEqual(idle.total, GitDay())
        XCTAssertEqual([idle.activeDays, idle.bestStreak, idle.projects.count, idle.otherTokens], [0, 0, 0, 0])
    }

    func testBestStreakCrossesMonths() {
        let one = GitDay(commits: 1, added: 0, deleted: 0)
        let keys = ["2026-11-29", "2026-11-30", "2026-12-01", "2026-12-02", "2026-12-03"]
        let summary = GitSummary(
            version: 1, generatedAt: Date(), partial: false,
            days: ["2026-11-29": one, "2026-11-30": one, "2026-12-01": one, "2026-12-03": one],
            projects: [], directories: []
        )
        let report = GitReport(summary: summary, requested: [], tokens: [:], tokensByDay: [:], period: keys.reversed())
        XCTAssertEqual(report.bestStreak, 3)
        XCTAssertEqual(report.activeDays, 4)
    }

    func testTokensByFolderAreCountedOnceAndStayOutOfTheHistoryFile() throws {
        let home = try temporaryDirectory()
        let project = home.appendingPathComponent(".claude/projects/-p")
        let sessions = home.appendingPathComponent(".codex/sessions")
        for url in [project, sessions] { try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true) }
        func reply(_ id: Int, _ folder: String) -> String {
            #"{"type":"assistant","cwd":"\#(folder)","requestId":"r\#(id)","timestamp":"2026-10-16T10:00:00Z","message":{"id":"m\#(id)","model":"claude-opus-5-5","usage":{"input_tokens":10,"output_tokens":1}}}"#
        }
        try Data([reply(1, "/secret/a"), reply(2, "/secret/b")].joined(separator: "\n").utf8)
            .write(to: project.appendingPathComponent("a.jsonl"))
        // A resumed session copies the first reply.
        try Data([reply(1, "/secret/a"), reply(3, "/secret/a")].joined(separator: "\n").utf8)
            .write(to: project.appendingPathComponent("b.jsonl"))
        func total(_ tokens: Int) -> String {
            #"{"timestamp":"2026-10-17T10:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":\#(tokens),"output_tokens":0}}}}"#
        }
        let codex = [
            #"{"timestamp":"2026-10-17T09:00:00Z","type":"session_meta","payload":{"id":"c","cwd":"/secret/a"}}"#, total(100),
            #"{"timestamp":"2026-10-17T10:00:00Z","type":"turn_context","payload":{"model":"gpt-5.5","cwd":"/secret/c"}}"#, total(150),
        ]
        try Data(codex.joined(separator: "\n").utf8).write(to: sessions.appendingPathComponent("rollout-1.jsonl"))

        let history = home.appendingPathComponent("activity.json")
        let scan = ActivityReader(home: home, historyURL: history).scan([.claude, .codex], timeZone: utc)
        XCTAssertEqual(scan.directories, [
            "/secret/a": ["2026-10-16": 22, "2026-10-17": 100], "/secret/b": ["2026-10-16": 11],
            "/secret/c": ["2026-10-17": 50],
        ])
        XCTAssertEqual(scan.days[.claude]?["2026-10-16"]?.tokens, 33)

        // The `limita` command reads this file too: its shape is a contract.
        let saved = try Data(contentsOf: history)
        XCTAssertFalse(String(decoding: saved, as: UTF8.self).contains("secret"))
        let json = try XCTUnwrap(JSONSerialization.jsonObject(with: saved) as? [String: [String: [String: Any]]])
        let day = try XCTUnwrap(json["claude"]?["2026-10-16"])
        XCTAssertEqual(Set(day.keys), ["tokens", "input", "output", "cacheWrite", "cacheRead", "messages", "models", "hours"])
        XCTAssertEqual(day["tokens"] as? Int, 33)
        XCTAssertEqual(day["models"] as? [String: Int], ["claude-opus-5-5": 33])
        XCTAssertEqual((day["hours"] as? [Int])?.count, 24)
    }

    func testDamagedHistoryIsNotOverwritten() throws {
        let home = try temporaryDirectory()
        let sessions = home.appendingPathComponent(".codex/sessions")
        try FileManager.default.createDirectory(at: sessions, withIntermediateDirectories: true)
        let line = #"{"timestamp":"2026-10-17T10:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":70,"output_tokens":0}}}}"#
        try Data(line.utf8).write(to: sessions.appendingPathComponent("rollout-1.jsonl"))
        let history = home.appendingPathComponent("activity.json")
        let reader = ActivityReader(home: home, historyURL: history)

        let damaged = Data(#"{"codex":{"2026-09-01":5"#.utf8)
        try damaged.write(to: history)
        XCTAssertEqual(reader.read([.codex], timeZone: utc)[.codex]?["2026-10-17"]?.tokens, 70)
        XCTAssertEqual(try Data(contentsOf: history), damaged)

        try FileManager.default.removeItem(at: history)
        _ = reader.read([.codex], timeZone: utc)
        XCTAssertTrue(FileManager.default.fileExists(atPath: history.path))
    }

    @MainActor
    func testHistoryIsSavedWhileThePanelIsClosed() async throws {
        let home = try temporaryDirectory()
        let history = home.appendingPathComponent("activity.json")
        let store = ActivityStore(reader: ActivityReader(home: home, historyURL: history), defaults: defaults())
        XCTAssertFalse(store.isExpanded)
        store.refresh([.codex])
        try await Task.sleep(for: .milliseconds(100))
        XCTAssertFalse(store.isLoaded, "the panel's own refresh still needs the panel")

        store.keepHistory([.codex])
        // Opened while that is under way: the panel gets its own, complete scan after it.
        store.isExpanded = true
        store.refresh([.codex])
        for _ in 0..<500 where !store.isLoaded { try await Task.sleep(for: .milliseconds(10)) }
        XCTAssertTrue(store.isLoaded)
        XCTAssertTrue(FileManager.default.fileExists(atPath: history.path))

        try FileManager.default.removeItem(at: history)
        store.keepHistory([.codex])
        try await Task.sleep(for: .milliseconds(200))
        XCTAssertFalse(FileManager.default.fileExists(atPath: history.path), "at most once an hour")
    }

    func testCommandLinkIsOnlyReplacedWhenItIsOurs() throws {
        let files = FileManager.default
        let folder = try temporaryDirectory()
        let app = folder.appendingPathComponent("Limita.app")
        let command = TerminalCommand(app: app, link: folder.appendingPathComponent("limita"))
        XCTAssertEqual(command.status, .unavailable)

        let helper = app.appendingPathComponent(TerminalCommand.pathInApp)
        try files.createDirectory(at: helper.deletingLastPathComponent(), withIntermediateDirectories: true)
        XCTAssertTrue(files.createFile(atPath: helper.path, contents: Data(), attributes: [.posixPermissions: 0o755]))
        XCTAssertEqual(command.status, .missing)

        func link(to path: String) throws {
            try? files.removeItem(at: command.link)
            try files.createSymbolicLink(atPath: command.link.path, withDestinationPath: path)
        }
        try link(to: helper.path)
        XCTAssertEqual(command.status, .installed)
        try link(to: "/Volumes/Old/Limita.app/" + TerminalCommand.pathInApp)
        XCTAssertEqual(command.status, .missing)
        try link(to: "/opt/other/limita")
        XCTAssertEqual(command.status, .taken)
        try files.removeItem(at: command.link)
        try Data().write(to: command.link)
        XCTAssertEqual(command.status, .taken)
    }

    @MainActor
    func testStoreRunsNothingUntilConnectedAndKeepsNumbersWhileBusy() async throws {
        let folder = try temporaryDirectory()
        let runs = folder.appendingPathComponent("runs")
        let busy = folder.appendingPathComponent("busy")
        let single = Self.answer.replacingOccurrences(of: "[3,null]", with: "[3]")
        let client = try client("""
            cat > /dev/null
            echo run >> '\(runs.path)'
            [ -e '\(busy.path)' ] && exit 4
            echo '\(single)'
            """)
        func count() -> Int { (try? String(contentsOf: runs, encoding: .utf8))?.split(separator: "\n").count ?? 0 }
        let settings = ServiceSettings(defaults: defaults())
        let store = GitStore(settings: settings, client: client)
        func settle() async throws {
            for _ in 0..<500 where store.isRefreshing { try await Task.sleep(for: .milliseconds(10)) }
            XCTAssertFalse(store.isRefreshing)
        }

        store.refresh(directories: ["/a"], force: true)
        XCTAssertFalse(store.isRefreshing)

        store.connect(directories: ["/a"])
        try await settle()
        XCTAssertEqual(store.summary?.projects.first?.name, "app")
        XCTAssertEqual(store.requested, ["/a"])
        XCTAssertTrue(GitStore(settings: settings, client: client).isConnected)

        store.refresh(directories: ["/a"])
        XCTAssertFalse(store.isRefreshing, "asked a moment ago")
        store.refresh(directories: ["/b"])
        XCTAssertTrue(store.isRefreshing, "a folder it was not asked about")
        try await settle()
        XCTAssertEqual(count(), 2)

        try Data().write(to: busy)
        store.refresh(directories: ["/b"], force: true)
        try await settle()
        XCTAssertEqual(store.problem, .busy)
        XCTAssertNotNil(store.summary)

        store.refresh(directories: ["/b"], force: true)
        store.disconnect()
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertNil(store.summary)
        XCTAssertNil(store.problem, "an answer after disconnecting is dropped")
        XCTAssertFalse(settings.gitConnected)
    }

    @MainActor
    func testShortNumbers() {
        XCTAssertEqual(GitSection.short(950), "950")
        XCTAssertEqual(GitSection.short(12_340), "12.3K")
        XCTAssertEqual(GitSection.short(4_500_000), "4.5M")
        XCTAssertEqual(GitSection.commits(1), "1 commit")
        XCTAssertEqual(GitSection.share(1, of: 4), "25%")
        XCTAssertEqual(GitSection.share(1, of: 500), "<1%")
        XCTAssertEqual(GitSection.share(0, of: 500), "0%")
        XCTAssertEqual(GitSection.share(0, of: 0), "—")
    }
}
