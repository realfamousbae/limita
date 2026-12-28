import XCTest
import AppKit
import Carbon.HIToolbox
import ImageIO
import CryptoKit
@testable import Limita

final class LimitaTests: XCTestCase {
    func testDashboardLocalCommands() {
        for pinned in [false, true] {
            func command(_ key: Int, _ flags: NSEvent.ModifierFlags) -> DashboardCommand? {
                DashboardCommand.resolve(key: UInt16(key), modifiers: flags, pinned: pinned)
            }
            XCTAssertEqual(command(kVK_Escape, []), .dismiss)
            XCTAssertEqual(command(kVK_ANSI_Comma, .command), .settings)
            XCTAssertEqual(command(kVK_ANSI_R, [.command, .capsLock]), .refresh)
            XCTAssertEqual(command(kVK_ANSI_C, [.function, .control]), pinned ? .center : nil)
            XCTAssertNil(command(kVK_ANSI_R, [.shift, .command]))
            XCTAssertNil(command(kVK_Escape, .option))
            XCTAssertNil(command(kVK_ANSI_C, .command))
            XCTAssertNil(command(kVK_Tab, .shift))
        }
    }

    func testTailLineReaderReadsBackwardsAcrossSmallChunks() throws {
        let file = try temporaryFile(contents: "первая\nsecond\nтретья\n")
        XCTAssertEqual(Array(TailLineReader(url: file, chunkSize: 3)), ["третья", "second", "первая"])
    }

    func testCodexReaderSkipsNewestSessionWithoutLimits() throws {
        let root = try temporaryDirectory()
        let sessions = root.appendingPathComponent("sessions/2026/09/19")
        let archived = root.appendingPathComponent("archived")
        try FileManager.default.createDirectory(at: sessions, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: archived, withIntermediateDirectories: true)

        let valid = sessions.appendingPathComponent("rollout-old.jsonl")
        let empty = sessions.appendingPathComponent("rollout-new.jsonl")
        let record = """
        {"payload":{"rate_limits":{"primary":{"used_percent":42,"window_minutes":300,"resets_at":1893456000},"secondary":{"used_percent":73,"window_minutes":10080,"resets_at":1894060800}}}}
        """
        try Data(record.utf8).write(to: valid)
        try Data("{\"payload\":{}}".utf8).write(to: empty)
        try FileManager.default.setAttributes([.modificationDate: Date(timeIntervalSince1970: 100)], ofItemAtPath: valid.path)
        try FileManager.default.setAttributes([.modificationDate: Date(timeIntervalSince1970: 200)], ofItemAtPath: empty.path)

        let state = CodexLimitsReader(
            sessionsDirectory: root.appendingPathComponent("sessions"),
            archivedSessionsDirectory: archived
        ).read(now: Date(timeIntervalSince1970: 200))

        XCTAssertEqual(state.snapshot?.fiveHour?.usedPercent, 42)
        XCTAssertEqual(state.snapshot?.sevenDay?.usedPercent, 73)
    }

    func testClaudeCaptureKeepsOnlyRateLimitsAndReaderReturnsFreshSnapshot() throws {
        let destination = try temporaryDirectory().appendingPathComponent("claude.json")
        let input = """
        {
          "session_id":"secret-session",
          "transcript_path":"/private/transcript.jsonl",
          "rate_limits":{
            "five_hour":{"used_percentage":18.5,"resets_at":"2030-01-01T10:00:00Z"},
            "seven_day":{"used_percentage":64,"resets_at":"2030-01-07T10:00:00.123Z"}
          }
        }
        """
        let now = Date(timeIntervalSince1970: 1_800_000_000)
        try ClaudeStatusCapture.capture(input: Data(input.utf8), destination: destination, now: now)

        let persisted = try String(contentsOf: destination, encoding: .utf8)
        XCTAssertFalse(persisted.contains("secret-session"))
        XCTAssertFalse(persisted.contains("transcript"))

        let state = ClaudeLimitsReader(cacheFile: destination).read(isConnected: true, now: now.addingTimeInterval(60))
        XCTAssertEqual(state.snapshot?.fiveHour?.usedPercent, 18.5)
        XCTAssertEqual(state.snapshot?.sevenDay?.usedPercent, 64)
        XCTAssertFalse(state.isStale)
    }

    func testClaudeCaptureDoesNotReplaceGoodCacheWhenLimitsAreMissing() throws {
        let destination = try temporaryDirectory().appendingPathComponent("claude.json")
        let valid = """
        {"rate_limits":{"five_hour":{"used_percentage":25,"resets_at":"2030-01-01T10:00:00Z"}}}
        """
        try ClaudeStatusCapture.capture(input: Data(valid.utf8), destination: destination)
        let original = try Data(contentsOf: destination)

        try ClaudeStatusCapture.capture(input: Data("{\"rate_limits\":null}".utf8), destination: destination)
        XCTAssertEqual(try Data(contentsOf: destination), original)
    }

    func testClaudeCaptureAcceptsNestedUtilizationShape() throws {
        let destination = try temporaryDirectory().appendingPathComponent("claude.json")
        let input = """
        {"rate_limits":{"limits":{"five_hour":{"utilization":0.4,"resets_at":1893456000}}}}
        """
        try ClaudeStatusCapture.capture(input: Data(input.utf8), destination: destination)

        let state = ClaudeLimitsReader(cacheFile: destination).read(isConnected: true)
        XCTAssertEqual(state.snapshot?.fiveHour?.usedPercent, 40)
        XCTAssertEqual(state.snapshot?.fiveHour?.resetsAt, Date(timeIntervalSince1970: 1_893_456_000))
    }

    // MARK: - Codex

    func testCodexReaderSkipsBucketsWithoutWindowsAndUsesRecordTimestamp() throws {
        let root = try temporaryDirectory()
        let sessions = root.appendingPathComponent("sessions")
        try FileManager.default.createDirectory(at: sessions, withIntermediateDirectories: true)
        let file = sessions.appendingPathComponent("rollout-a.jsonl")
        let lines = [
            #"{"timestamp":"2026-09-23T11:29:40.211Z","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","primary":{"used_percent":1.0,"window_minutes":300,"resets_at":1790180964},"secondary":{"used_percent":98.0,"window_minutes":10080,"resets_at":1790268541}}}}"#,
            #"{"timestamp":"2026-09-23T11:30:00Z","payload":{"type":"message","text":"hello"}}"#,
            #"{"timestamp":"2026-09-23T11:31:00Z","payload":{"type":"token_count","rate_limits":{"limit_id":"premium","primary":null,"secondary":null}}}"#,
        ]
        try Data(lines.joined(separator: "\n").utf8).write(to: file)

        let state = CodexLimitsReader(
            sessionsDirectory: sessions,
            archivedSessionsDirectory: root.appendingPathComponent("missing")
        ).read(now: ISO8601DateFormatter.parseFlexible("2026-09-23T11:35:00Z")!)

        XCTAssertEqual(state.snapshot?.fiveHour?.usedPercent, 1)
        XCTAssertEqual(state.snapshot?.sevenDay?.usedPercent, 98)
        XCTAssertEqual(state.snapshot?.capturedAt, ISO8601DateFormatter.parseFlexible("2026-09-23T11:29:40.211Z"))
        XCTAssertFalse(state.isStale)
    }

    func testCodexAppServerResponsePrefersCodexBucket() throws {
        let response = #"{"id":2,"result":{"rateLimits":{"limitId":"premium","primary":null,"secondary":null},"rateLimitsByLimitId":{"codex":{"limitId":"codex","primary":{"usedPercent":3,"windowDurationMins":300,"resetsAt":1790215642},"secondary":{"usedPercent":98,"windowDurationMins":10080,"resetsAt":1790268541}}}}}"#
        let now = Date(timeIntervalSince1970: 1_790_200_000)
        let snapshot = try CodexLiveClient.reading(fromResponse: Data(response.utf8), capturedAt: now).snapshot
        XCTAssertEqual(snapshot.fiveHour, LimitWindow(usedPercent: 3, resetsAt: Date(timeIntervalSince1970: 1_790_215_642)))
        XCTAssertEqual(snapshot.sevenDay?.usedPercent, 98)
        XCTAssertEqual(snapshot.capturedAt, now)

        let error = #"{"id":2,"error":{"code":-32600,"message":"not logged in"}}"#
        XCTAssertThrowsError(try CodexLiveClient.reading(fromResponse: Data(error.utf8), capturedAt: now))
    }

    func testClaudeUsageResponseIsParsedAsPercent() throws {
        let response = #"{"five_hour":{"utilization":1.0,"resets_at":"2026-09-24T04:59:59.943648+00:00"},"seven_day":{"utilization":37.0,"resets_at":"2026-09-28T11:00:00+00:00"},"seven_day_opus":null}"#
        let snapshot = try ClaudeLiveClient.reading(fromResponse: Data(response.utf8), capturedAt: Date()).snapshot
        XCTAssertEqual(snapshot.fiveHour?.usedPercent, 1, "utilization is already a percentage")
        XCTAssertEqual(
            snapshot.fiveHour?.resetsAt?.timeIntervalSince1970 ?? 0,
            ISO8601DateFormatter.parseFlexible("2026-09-24T04:59:59Z")!.timeIntervalSince1970,
            accuracy: 1
        )
        XCTAssertEqual(snapshot.sevenDay?.usedPercent, 37)
        XCTAssertThrowsError(try ClaudeLiveClient.reading(fromResponse: Data("{}".utf8), capturedAt: Date()))
    }

    func testCodexDetailsReadResetsAndCredits() throws {
        let response = #"{"id":2,"result":{"rateLimits":{"primary":{"usedPercent":1,"windowDurationMins":300,"resetsAt":1790215642},"secondary":null,"credits":{"hasCredits":true,"unlimited":false,"balance":"250"}},"rateLimitsByLimitId":null,"rateLimitResetCredits":{"availableCount":2,"credits":null}}}"#
        let details = try CodexLiveClient.reading(fromResponse: Data(response.utf8), capturedAt: Date()).details
        XCTAssertEqual(details.limitResets, 2)
        XCTAssertEqual(details.codexCredits, 250)
        XCTAssertEqual(details.codexCredits.map { $0 / AccountDetails.codexCreditsPerDollar }, 10)
        XCTAssertFalse(details.codexCreditsUnlimited)
    }

    func testClaudeDetailsReadCloudAndUsageCredits() throws {
        // Trimmed from a real /api/oauth/usage response.
        let response = #"""
        {"five_hour":{"utilization":33.0,"resets_at":"2026-09-24T00:10:00.439325+00:00"},
         "seven_day":{"utilization":7.0,"resets_at":"2026-09-28T11:00:00.439346+00:00"},
         "iguana_necktie":{"utilization":4.910254,"resets_at":"2026-11-05T07:59:00+00:00","limit_dollars":100,"used_dollars":4.910254,"remaining_dollars":95.089746},
         "spend":{"used":{"amount_minor":0,"currency":"USD","exponent":2},"limit":null,"enabled":false,"balance":null}}
        """#
        let details = try ClaudeLiveClient.reading(fromResponse: Data(response.utf8), capturedAt: Date()).details
        XCTAssertEqual(details.cloudCredits?.remaining ?? 0, 95.09, accuracy: 0.01)
        XCTAssertEqual(details.cloudCredits?.limit, 100)
        XCTAssertEqual(details.cloudCredits?.expiresAt, ISO8601DateFormatter.parseFlexible("2026-11-05T07:59:00Z"))
        XCTAssertEqual(details.claudeUsageCredits, .off)
        XCTAssertNil(details.limitResets)

        let enabled = #"{"five_hour":{"utilization":1},"spend":{"enabled":true,"used":{"amount_minor":1250,"exponent":2},"limit":{"amount_minor":5000,"exponent":2}}}"#
        XCTAssertEqual(
            try ClaudeLiveClient.reading(fromResponse: Data(enabled.utf8), capturedAt: Date()).details.claudeUsageCredits,
            .spent(dollars: 12.5, limit: 50)
        )

        let withBalance = #"{"five_hour":{"utilization":1},"spend":{"enabled":true,"balance":{"amount_minor":2000,"exponent":2}},"iguana_necktie":"unexpected"}"#
        let parsed = try ClaudeLiveClient.reading(fromResponse: Data(withBalance.utf8), capturedAt: Date()).details
        XCTAssertEqual(parsed.claudeUsageCredits, .balance(dollars: 20))
        XCTAssertNil(parsed.cloudCredits, "a changed shape hides the row instead of failing")
    }

    func testDetailRowsFormatting() {
        var codex = AccountDetails()
        codex.limitResets = 0
        codex.codexCredits = 250
        XCTAssertEqual(ExpandedView.detailRows(for: .codex, details: codex).map(\.value), ["0", "250 credits · $10.00"])

        var claude = AccountDetails()
        claude.claudeUsageCredits = .off
        claude.cloudCredits = .init(remaining: 95.089746, limit: 100, expiresAt: nil)
        XCTAssertEqual(ExpandedView.detailRows(for: .claude, details: claude), [], "Claude's credits are meters")
    }

    func testCreditMeters() throws {
        let now = try XCTUnwrap(ISO8601DateFormatter.parseFlexible("2026-10-21T19:00:00Z"))
        var details = AccountDetails()
        details.claudeUsageCredits = .off
        details.cloudCredits = .init(
            remaining: 163.053854, limit: 250, expiresAt: ISO8601DateFormatter.parseFlexible("2026-11-05T07:59:00Z")
        )
        let meters = ExpandedView.creditMeters(for: .claude, details: details, now: now)
        XCTAssertEqual(meters.count, 1, "usage credits that are off are hidden")
        XCTAssertEqual(meters[0].title, "CLOUD CREDITS")
        XCTAssertEqual(meters[0].value, "35%", "the percentage is what is spent")
        XCTAssertEqual(meters[0].amount, "$163 OF $250 LEFT", "the dollars are what is left")
        XCTAssertEqual(meters[0].fill, 0.348, accuracy: 0.001, "the bar shows what is spent")
        XCTAssertEqual(meters[0].used, 0.348, accuracy: 0.001)
        XCTAssertTrue(meters[0].caption.hasPrefix("EXPIRES ON NOV"), meters[0].caption)

        details.claudeUsageCredits = .spent(dollars: 12.5, limit: 50)
        details.cloudCredits = .init(remaining: 5.5, limit: 100, expiresAt: now.addingTimeInterval(90 * 60))
        let spent = ExpandedView.creditMeters(for: .claude, details: details, now: now)
        XCTAssertEqual(spent[0], .init(title: "USAGE CREDITS", value: "25%", amount: "$38 OF $50 LEFT",
                                       fill: 0.25, used: 0.25, caption: "SPEND LIMIT"))
        XCTAssertEqual(spent[1].amount, "$5.50 OF $100 LEFT", "cents below $10")
        XCTAssertEqual(spent[1].caption, "EXPIRES IN 1 HOUR 30 MIN", "a near expiry counts down")

        details.cloudCredits = .init(remaining: 5.5, limit: 100, expiresAt: now.addingTimeInterval(4 * 86400 + 19 * 3600 + 60))
        XCTAssertEqual(ExpandedView.creditMeters(for: .claude, details: details, now: now)[1].caption, "EXPIRES IN 4 DAYS 19 HOURS")
        details.cloudCredits = .init(remaining: 0, limit: 250, expiresAt: now.addingTimeInterval(4 * 86400 + 19 * 3600 + 60))
        XCTAssertEqual(ExpandedView.creditMeters(for: .claude, details: details, now: now)[1].caption, "DISAPPEARS IN 4 DAYS 19 HOURS", "nothing left to expire")
        details.cloudCredits = .init(remaining: 0, limit: 250, expiresAt: now.addingTimeInterval(30 * 86400))
        XCTAssertTrue(ExpandedView.creditMeters(for: .claude, details: details, now: now)[1].caption.hasPrefix("DISAPPEARS ON "))
        details.cloudCredits = .init(remaining: 5.5, limit: 100, expiresAt: nil)
        XCTAssertEqual(ExpandedView.creditMeters(for: .claude, details: details, now: now)[1].caption, "NO EXPIRY DATE")
        details.cloudCredits = .init(remaining: 5.5, limit: 100, expiresAt: now)
        XCTAssertEqual(ExpandedView.creditMeters(for: .claude, details: details, now: now).count, 1, "expired credits are gone")

        details.claudeUsageCredits = .balance(dollars: 20)
        details.cloudCredits = nil
        XCTAssertEqual(ExpandedView.creditMeters(for: .claude, details: details, now: now).map(\.value), ["$20.00"])
        XCTAssertEqual(ExpandedView.creditMeters(for: .claude, details: AccountDetails(), now: now), [], "missing values hide meters")
        XCTAssertEqual(ExpandedView.creditMeters(for: .codex, details: details, now: now), [])
    }

    func testClaudeUsageResponseReadsPerModelLimits() throws {
        // Trimmed from a real Max-plan response: the Fable window has no key of its own.
        let response = #"""
        {"five_hour":{"utilization":19.0,"resets_at":"2026-10-21T20:39:59.943268+00:00"},
         "seven_day":{"utilization":3.0,"resets_at":"2026-10-26T10:59:59.943294+00:00"},
         "seven_day_opus":null,
         "limits":[
          {"kind":"session","group":"session","percent":19,"resets_at":"2026-10-21T20:39:59.943268+00:00","scope":null},
          {"kind":"weekly_all","group":"weekly","percent":3,"resets_at":"2026-10-26T10:59:59.943294+00:00","scope":null},
          {"kind":"weekly_scoped","group":"weekly","percent":4,"resets_at":"2026-10-26T10:59:59.943559+00:00",
           "scope":{"model":{"id":null,"display_name":"Fable"},"surface":null}},
          {"kind":"weekly_scoped","group":"weekly","percent":"odd","scope":{"model":{"display_name":"Broken"}}}
         ]}
        """#
        let snapshot = try ClaudeLiveClient.reading(fromResponse: Data(response.utf8), capturedAt: Date()).snapshot
        XCTAssertEqual(snapshot.fiveHour?.usedPercent, 19)
        XCTAssertEqual(snapshot.scoped.count, 1, "plan-wide and malformed entries are skipped")
        XCTAssertEqual(snapshot.scoped.first?.title, "FABLE 7 DAYS")
        XCTAssertEqual(snapshot.scoped.first?.window.usedPercent, 4)
        XCTAssertNotNil(snapshot.scoped.first?.window.resetsAt)
        XCTAssertEqual(snapshot.resetDates.count, 3)

        let twoLimits = #"{"five_hour":{"utilization":1},"seven_day":{"utilization":2},"limits":"unexpected"}"#
        let plain = try ClaudeLiveClient.reading(fromResponse: Data(twoLimits.utf8), capturedAt: Date()).snapshot
        XCTAssertEqual(plain.scoped, [], "an odd limits list costs only the per-model windows")
        XCTAssertEqual(plain.sevenDay?.usedPercent, 2)
    }

    func testRateLimitPauseDoublesAndHonoursRetryAfter() {
        XCTAssertEqual(LimitsStore.rateLimitPause(streak: 1, retryAfter: nil), 5 * 60)
        XCTAssertEqual(LimitsStore.rateLimitPause(streak: 2, retryAfter: nil), 10 * 60)
        XCTAssertEqual(LimitsStore.rateLimitPause(streak: 9, retryAfter: nil), 30 * 60, "capped at half an hour")
        XCTAssertEqual(LimitsStore.rateLimitPause(streak: 1, retryAfter: 45 * 60), 45 * 60, "the server may ask for longer")
        XCTAssertEqual(LimitsStore.rateLimitPause(streak: 1, retryAfter: 9 * 3600), 2 * 3600, "but not for ever")

        let now = Date(timeIntervalSince1970: 1_700_000_000)
        XCTAssertEqual(ClaudeLiveClient.retryAfter("120", now: now), 120)
        XCTAssertEqual(ClaudeLiveClient.retryAfter("Tue, 14 Nov 2023 22:18:20 GMT", now: now), 300)
        XCTAssertNil(ClaudeLiveClient.retryAfter("soon", now: now))
    }

    func testClaudeUsageResponseReadsTheWeeklyShare() throws {
        // `limit_index` counts every entry of `limits`, the malformed one included.
        let response = #"""
        {"five_hour":{"utilization":1},"seven_day":{"utilization":24},
         "limits":[
          {"kind":"session","group":"session","percent":1,"scope":null},
          {"kind":"weekly_scoped","group":"weekly","percent":"odd","scope":{"model":{"display_name":"Broken"}}},
          {"kind":"weekly_scoped","group":"weekly","percent":23,"scope":{"model":{"display_name":"Fable"}}}
         ],
         "weekly_scoped_shares":[
          {"limit_index":2,"used_percent_of_weekly":12,"allowance_percent_of_weekly":50},
          {"limit_index":"odd"}
         ]}
        """#
        let snapshot = try ClaudeLiveClient.reading(fromResponse: Data(response.utf8), capturedAt: Date()).snapshot
        XCTAssertEqual(snapshot.scoped.first?.weeklyShare, .init(usedPercent: 12, allowancePercent: 50))
        XCTAssertEqual(snapshot.scoped.first?.weeklySharePercent(), 12)
        XCTAssertEqual(ExpandedView.weeklyShareText(used: 12, allowance: 50), "12% OF WEEKLY · MAX 50%")
        XCTAssertEqual(ExpandedView.weeklyShareText(used: 12, allowance: nil), "12% OF WEEKLY")

        let expired = ScopedWindow(
            name: "Fable", isWeekly: true, window: .init(usedPercent: 23, resetsAt: Date(timeIntervalSinceNow: -60)),
            weeklyShare: .init(usedPercent: 12, allowancePercent: 50)
        )
        XCTAssertEqual(expired.weeklySharePercent(), 0, "a reset window has used nothing yet")
    }

    func testNewerStatusLineKeepsThePerModelWindows() {
        let live = LimitSnapshot(
            fiveHour: .init(usedPercent: 19, resetsAt: nil), sevenDay: .init(usedPercent: 3, resetsAt: nil),
            capturedAt: Date(timeIntervalSince1970: 100),
            scoped: [ScopedWindow(name: "Fable", isWeekly: true, window: .init(usedPercent: 4, resetsAt: nil))]
        )
        let local = LimitSnapshot(
            fiveHour: .init(usedPercent: 21, resetsAt: nil), sevenDay: .init(usedPercent: 3, resetsAt: nil),
            capturedAt: Date(timeIntervalSince1970: 200)
        )
        let now = Date(timeIntervalSince1970: 210)
        let merged = LimitsStore.merge(.fresh(local), live: live, staleAfter: 1800, now: now).snapshot
        XCTAssertEqual(merged?.fiveHour?.usedPercent, 21, "the newer numbers win")
        XCTAssertEqual(merged?.scoped, live.scoped, "the Fable meter stays")
        XCTAssertEqual(LimitsStore.merge(.unavailable(reason: "x"), live: live, staleAfter: 1800, now: now).snapshot, live)
    }

    func testCodexShowsRemainingAndClaudeShowsUsed() {
        let now = Date(timeIntervalSince1970: 0)
        let window = LimitWindow(usedPercent: 3, resetsAt: Date(timeIntervalSince1970: 100))
        XCTAssertEqual(window.shownText(for: .codex, at: now), "97%")
        XCTAssertEqual(window.shownText(for: .claude, at: now), "3%")
        XCTAssertEqual(LimitWindow(usedPercent: 120, resetsAt: nil).shownPercent(for: .codex), 0, "over the limit")
        let expired = Date(timeIntervalSince1970: 200)
        XCTAssertEqual(window.shownText(for: .codex, at: expired), "100%", "a reset window is full again")
    }

    func testExpiredWindowDisplaysZero() {
        let window = LimitWindow(usedPercent: 80, resetsAt: Date(timeIntervalSince1970: 1000))
        XCTAssertEqual(window.displayPercent(at: Date(timeIntervalSince1970: 999)), 80)
        XCTAssertEqual(window.displayPercent(at: Date(timeIntervalSince1970: 1000)), 0)
        XCTAssertEqual(window.resetText(at: Date(timeIntervalSince1970: 2000)), "window reset")
    }

    // MARK: - Traffic light and plans without a 5-hour limit

    func testLevelThresholdsTakeTheMoreSevereColourOnTheBoundary() {
        let cases: [(used: Double, level: LimitLevel)] = [
            (0, .normal), (69.9, .normal), (70, .warning), (89.9, .warning), (90, .critical), (100, .critical),
        ]
        for (used, level) in cases {
            XCTAssertEqual(LimitLevel(usedPercent: used), level, "used \(used) %")
        }
    }

    func testCodexLevelFollowsTheSameThresholdsAsLeft() {
        let now = Date(timeIntervalSince1970: 0)
        func level(left: Double) -> LimitLevel? {
            let window = LimitWindow(usedPercent: 100 - left, resetsAt: nil)
            return ServiceState.fresh(LimitSnapshot(fiveHour: window, sevenDay: nil, capturedAt: now)).level(at: now)
        }
        XCTAssertEqual(level(left: 100), .normal)
        XCTAssertEqual(level(left: 30.1), .normal)
        XCTAssertEqual(level(left: 30), .warning)
        XCTAssertEqual(level(left: 10.1), .warning)
        XCTAssertEqual(level(left: 10), .critical)
        XCTAssertEqual(level(left: 0), .critical)
    }

    func testLevelFollowsFiveHourWindowOnlyAndStaleKeepsIt() {
        let now = Date(timeIntervalSince1970: 0)
        let snapshot = LimitSnapshot(
            fiveHour: LimitWindow(usedPercent: 20, resetsAt: nil),
            sevenDay: LimitWindow(usedPercent: 95, resetsAt: nil),
            capturedAt: now
        )
        XCTAssertEqual(ServiceState.fresh(snapshot).level(at: now), .normal, "the weekly window does not count")
        XCTAssertEqual(ServiceState.stale(snapshot).level(at: now), .normal)
        XCTAssertNil(ServiceState.unavailable(reason: "x").level(at: now))
    }

    func testTeamPlanReportsOnlyTheWeeklyWindow() throws {
        // As logged by Codex on a Team plan: the weekly window is `primary`, no `secondary`.
        let root = try temporaryDirectory()
        let file = root.appendingPathComponent("rollout-team.jsonl")
        let line = #"{"timestamp":"2026-09-13T16:30:00Z","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","limit_name":null,"primary":{"used_percent":34.0,"window_minutes":10080,"resets_at":1789897438},"secondary":null,"plan_type":"team"}}}"#
        try Data(line.utf8).write(to: file)

        let snapshot = try XCTUnwrap(CodexLimitsReader.lastSnapshot(in: file, fallbackDate: Date()))
        XCTAssertNil(snapshot.fiveHour)
        XCTAssertEqual(snapshot.sevenDay?.usedPercent, 34)
        XCTAssertTrue(snapshot.hasNoFiveHourLimit)

        let now = Date(timeIntervalSince1970: 1_789_800_000)
        let state = ServiceState.fresh(snapshot)
        XCTAssertEqual(MiniPillView.label(for: .codex, state: state, now: now), "7d 66% left")
        XCTAssertEqual(state.level(at: now), .normal)
        let nearlyOut = LimitSnapshot(
            fiveHour: nil, sevenDay: LimitWindow(usedPercent: 92, resetsAt: nil), capturedAt: now, hasNoFiveHourLimit: true
        )
        XCTAssertEqual(ServiceState.fresh(nearlyOut).level(at: now), .critical, "the dot follows the weekly window")
    }

    func testTeamPlanShapeFromAppServer() throws {
        let response = #"{"id":2,"result":{"rateLimitsByLimitId":{"codex":{"limitId":"codex","primary":{"usedPercent":34,"windowDurationMins":10080,"resetsAt":1789897438},"secondary":null}}}}"#
        let snapshot = try CodexLiveClient.reading(fromResponse: Data(response.utf8), capturedAt: Date()).snapshot
        XCTAssertTrue(snapshot.hasNoFiveHourLimit)
        XCTAssertEqual(snapshot.headline?.label, "7d")
    }

    func testFreePlanReportsAThirtyDayWindow() throws {
        let response = #"{"id":2,"result":{"ordinaryUsageAllowed":true,"rateLimits":{"limitId":"codex","primary":{"usedPercent":12,"windowDurationMins":43200,"resetsAt":1796393128},"secondary":null,"credits":{"hasCredits":false,"unlimited":false,"balance":null},"planType":"free"},"rateLimitsByLimitId":{"codex":{"limitId":"codex","primary":{"usedPercent":12,"windowDurationMins":43200,"resetsAt":1796393128},"secondary":null,"credits":{"hasCredits":false,"unlimited":false,"balance":null},"planType":"free"}},"rateLimitResetCredits":{"availableCount":0,"credits":null}}}"#
        let reading = try CodexLiveClient.reading(fromResponse: Data(response.utf8), capturedAt: Date())
        let snapshot = reading.snapshot
        XCTAssertNil(snapshot.fiveHour)
        XCTAssertEqual(snapshot.sevenDay?.usedPercent, 12)
        XCTAssertEqual(snapshot.longWindowSpan, 30)
        XCTAssertFalse(snapshot.isLongWindowWeekly)
        XCTAssertEqual(snapshot.longWindowTitle, "30 DAYS")
        XCTAssertTrue(snapshot.hasNoFiveHourLimit)
        XCTAssertEqual(snapshot.headline?.label, "30d")
        XCTAssertEqual(reading.details.plan, "Free")
        XCTAssertNil(reading.details.codexCredits)
    }

    func testFreePlanSessionLogReportsTheThirtyDayWindow() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        let file = directory.appendingPathComponent("rollout-free.jsonl")
        try #"{"timestamp":"2026-11-04T10:00:00Z","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","primary":{"used_percent":5.0,"window_minutes":43200,"resets_at":1796393128},"secondary":null,"plan_type":"free"}}}"#
            .write(to: file, atomically: true, encoding: .utf8)
        let snapshot = try XCTUnwrap(CodexLimitsReader.lastSnapshot(in: file, fallbackDate: Date()))
        XCTAssertEqual(snapshot.sevenDay?.usedPercent, 5)
        XCTAssertEqual(snapshot.longWindowSpan, 30)
        XCTAssertTrue(snapshot.hasNoFiveHourLimit)
    }

    func testSnapshotStoredBeforeLongWindowDaysReadsAsWeekly() throws {
        let stored = #"{"fiveHour":null,"sevenDay":{"usedPercent":40},"capturedAt":0,"hasNoFiveHourLimit":true,"scoped":[]}"#
        let snapshot = try JSONDecoder().decode(LimitSnapshot.self, from: Data(stored.utf8))
        XCTAssertEqual(snapshot.longWindowSpan, 7)
        XCTAssertEqual(snapshot.longWindowTitle, "7 DAYS")
        XCTAssertEqual(snapshot.headline?.label, "7d")
    }

    func testCodexProHasNoFiveHourLimitWhereverTheWeeklyWindowComes() throws {
        let weekly = #"{"usedPercent":34,"windowDurationMins":10080,"resetsAt":1789897438}"#
        for (type, name) in [("prolite", "Pro 100"), ("pro", "Pro 200"), ("promax", "Pro 500")] {
            for shape in [#""primary":\#(weekly),"secondary":null"#, #""primary":null,"secondary":\#(weekly)"#] {
                let response = #"{"id":2,"result":{"rateLimitsByLimitId":{"codex":{\#(shape),"planType":"\#(type)"}}}}"#
                let reading = try CodexLiveClient.reading(fromResponse: Data(response.utf8), capturedAt: Date())
                XCTAssertTrue(reading.snapshot.hasNoFiveHourLimit)
                XCTAssertEqual(reading.details.plan, name)
            }
        }
    }

    func testOnlyAMissingFiveHourLimitCanBeFolded() {
        let weekly = LimitWindow(usedPercent: 40, resetsAt: nil)
        let now = Date(timeIntervalSince1970: 0)
        XCTAssertEqual(ExpandedView.fiveHourFold(LimitSnapshot(fiveHour: nil, sevenDay: weekly, capturedAt: now, hasNoFiveHourLimit: true)), "5 HOURS")
        XCTAssertNil(ExpandedView.fiveHourFold(LimitSnapshot(fiveHour: weekly, sevenDay: weekly, capturedAt: now)))
        XCTAssertNil(ExpandedView.fiveHourFold(LimitSnapshot(fiveHour: nil, sevenDay: weekly, capturedAt: now)))
    }

    func testCodexPlanNames() {
        XCTAssertEqual(CodexLimitsReader.planName("plus"), "Plus")
        XCTAssertEqual(CodexLimitsReader.planName("self_serve_business_usage_based"), "Business")
        XCTAssertEqual(CodexLimitsReader.planName("enterprise_cbp_trial"), "Enterprise")
        XCTAssertNil(CodexLimitsReader.planName("unknown"))
        XCTAssertNil(CodexLimitsReader.planName(nil))
    }

    func testOnlyUltraTurnsAMissingClaudeWindowIntoNoLimit() throws {
        let now = Date(timeIntervalSince1970: 0)
        let weeklyOnly = Data(#"{"five_hour":null,"seven_day":{"utilization":40,"resets_at":"2030-01-01T00:00:00Z"}}"#.utf8)
        XCTAssertTrue(try ClaudeLiveClient.reading(fromResponse: weeklyOnly, capturedAt: now, plan: "Ultra").snapshot.hasNoFiveHourLimit)
        XCTAssertFalse(try ClaudeLiveClient.reading(fromResponse: weeklyOnly, capturedAt: now, plan: "Max").snapshot.hasNoFiveHourLimit)
        XCTAssertFalse(try ClaudeLiveClient.reading(fromResponse: weeklyOnly, capturedAt: now).snapshot.hasNoFiveHourLimit)

        // An Ultra account awaiting verification keeps its temporary 5-hour limit.
        let both = Data(#"{"five_hour":{"utilization":12,"resets_at":"2030-01-01T00:00:00Z"},"seven_day":{"utilization":40,"resets_at":"2030-01-01T00:00:00Z"}}"#.utf8)
        let verifying = try ClaudeLiveClient.reading(fromResponse: both, capturedAt: now, plan: "Ultra").snapshot
        XCTAssertFalse(verifying.hasNoFiveHourLimit)
        XCTAssertEqual(verifying.fiveHour?.usedPercent, 12)
    }

    func testNewerStatusLineKeepsTheMissingFiveHourLimit() {
        let weekly = LimitWindow(usedPercent: 40, resetsAt: nil)
        let live = LimitSnapshot(fiveHour: nil, sevenDay: weekly, capturedAt: Date(timeIntervalSince1970: 100), hasNoFiveHourLimit: true)
        let now = Date(timeIntervalSince1970: 200)
        let statusLine = LimitSnapshot(fiveHour: nil, sevenDay: weekly, capturedAt: now)
        XCTAssertTrue(LimitsStore.merge(.fresh(statusLine), live: live, staleAfter: 3600, now: now).snapshot?.hasNoFiveHourLimit == true)

        // A 5-hour window that came back wins over the old word.
        let window = LimitWindow(usedPercent: 5, resetsAt: nil)
        let back = LimitSnapshot(fiveHour: window, sevenDay: weekly, capturedAt: now)
        XCTAssertEqual(LimitsStore.merge(.fresh(back), live: live, staleAfter: 3600, now: now).snapshot?.fiveHour, window)
        XCTAssertFalse(LimitsStore.merge(.fresh(back), live: live, staleAfter: 3600, now: now).snapshot?.hasNoFiveHourLimit == true)
    }

    func testMissingFiveHourWindowIsUnknownUnlessTheSourceSaysSo() throws {
        let now = Date(timeIntervalSince1970: 0)
        // Weekly window reported in `secondary` with `primary` missing: not proof of "no limit".
        let payload = CodexLimitsReader.RateLimitsPayload(
            primary: nil,
            secondary: .init(usedPercent: 40, windowMinutes: 10080, resetsAt: nil)
        )
        let codex = CodexLimitsReader.snapshot(from: payload, capturedAt: now)
        XCTAssertFalse(codex.hasNoFiveHourLimit)
        XCTAssertEqual(MiniPillView.label(for: .codex, state: .fresh(codex), now: now), "5h —")
        XCTAssertNil(ServiceState.fresh(codex).level(at: now))

        // Without the network source's word, a missing Claude window stays unknown.
        let claude = LimitSnapshot(fiveHour: nil, sevenDay: LimitWindow(usedPercent: 40, resetsAt: nil), capturedAt: now)
        XCTAssertFalse(claude.hasNoFiveHourLimit)
        XCTAssertEqual(MiniPillView.label(for: .claude, state: .fresh(claude), now: now), "5h —")

        // The flag cannot be set when a 5-hour window exists.
        let both = LimitSnapshot(
            fiveHour: LimitWindow(usedPercent: 1, resetsAt: nil), sevenDay: LimitWindow(usedPercent: 2, resetsAt: nil),
            capturedAt: now, hasNoFiveHourLimit: true
        )
        XCTAssertFalse(both.hasNoFiveHourLimit)
    }

    func testNoDataIsNotNoLimit() {
        let now = Date(timeIntervalSince1970: 0)
        let empty = LimitSnapshot(fiveHour: nil, sevenDay: nil, capturedAt: now)
        XCTAssertFalse(empty.hasNoFiveHourLimit)
        XCTAssertEqual(MiniPillView.label(for: .codex, state: .fresh(empty), now: now), "5h —")
        XCTAssertNil(ServiceState.fresh(empty).level(at: now))
        XCTAssertEqual(MiniPillView.label(for: .claude, state: .unavailable(reason: "x"), now: now), "5h —")

        let both = LimitSnapshot(
            fiveHour: LimitWindow(usedPercent: 12, resetsAt: nil),
            sevenDay: LimitWindow(usedPercent: 40, resetsAt: nil),
            capturedAt: now
        )
        XCTAssertFalse(both.hasNoFiveHourLimit)
        XCTAssertEqual(MiniPillView.label(for: .claude, state: .fresh(both), now: now), "5h 12% used")
    }

    // MARK: - Menu-bar icon

    @MainActor
    func testMenuBarIconToggleStartsVisibleAndNotifies() {
        let store = LimitsStore(
            settings: ServiceSettings(defaults: UserDefaults(suiteName: "limita-tests-\(UUID().uuidString)")!),
            detectInstalled: { [] }
        )
        XCTAssertTrue(store.showsMenuBarIcon, "every launch starts with the icon")
        var seen: [Bool] = []
        store.onMenuBarIconChange = { seen.append($0) }
        store.showsMenuBarIcon.toggle()
        store.showsMenuBarIcon.toggle()
        XCTAssertEqual(seen, [false, true])
    }

    // MARK: - Reset countdown

    func testResetCountdownFormat() {
        let minute: TimeInterval = 60
        let hour: TimeInterval = 3600
        let day: TimeInterval = 86400
        var cases: [(TimeInterval, String)] = []
        cases.append((1, "1 min"))
        cases.append((59, "1 min"))
        cases.append((minute, "1 min"))
        cases.append((minute + 1, "2 min"))
        cases.append((59 * minute, "59 min"))
        cases.append((59 * minute + 1, "1 hour 0 min"))
        cases.append((hour, "1 hour 0 min"))
        cases.append((hour + 42 * minute, "1 hour 42 min"))
        cases.append((4 * hour + 59 * minute + 59, "5 hours 0 min"))
        cases.append((23 * hour + 59 * minute, "23 hours 59 min"))
        cases.append((day, "1 day 0 hours 0 min"))
        cases.append((day + 1, "1 day 0 hours 1 min"))
        cases.append((4 * day + 2 * hour + 5 * minute, "4 days 2 hours 5 min"))
        cases.append((7 * day - minute, "6 days 23 hours 59 min"))
        for (interval, text) in cases {
            XCTAssertEqual(LimitWindow.durationText(interval), text, "\(interval) s")
        }
        let now = Date(timeIntervalSince1970: 0)
        let window = LimitWindow(usedPercent: 10, resetsAt: Date(timeIntervalSince1970: 90 * 60))
        XCTAssertEqual(window.resetText(at: now), "resets in 1 hour 30 min")
        XCTAssertEqual(window.resetText(at: Date(timeIntervalSince1970: 90 * 60)), "window reset")
        XCTAssertEqual(LimitWindow.longestResetText, "resets in \(LimitWindow.durationText(7 * 86400 - 60))")
    }

    func testResetTicksLandWhenTheMinuteChanges() {
        let reset = Date(timeIntervalSince1970: 1000)
        let ticks = ResetTicks(resets: [reset])
        // 1000 - 10 = 990 s left: shows 17 min until 960 s left, i.e. t = 40.
        XCTAssertEqual(ticks.next(after: Date(timeIntervalSince1970: 10)), Date(timeIntervalSince1970: 40))
        XCTAssertEqual(ticks.next(after: Date(timeIntervalSince1970: 40)), Date(timeIntervalSince1970: 70), "on a boundary, the next minute")
        XCTAssertEqual(ticks.next(after: Date(timeIntervalSince1970: 980)), Date(timeIntervalSince1970: 1000), "the reset itself")
        XCTAssertEqual(ticks.next(after: Date(timeIntervalSince1970: 1000)), Date(timeIntervalSince1970: 1030), "only the 30 s tick after it")
        for start in stride(from: 0.0, to: 1000, by: 7) {
            let now = Date(timeIntervalSince1970: start)
            let next = ticks.next(after: now)
            let before = LimitWindow.durationText(reset.timeIntervalSince(now))
            let justBefore = next.addingTimeInterval(-0.01)
            XCTAssertEqual(LimitWindow.durationText(reset.timeIntervalSince(justBefore)), before, "no change is missed before \(next)")
        }
        XCTAssertGreaterThan(BezelPanelController.columnWidth, 272, "wide enough for the longest countdown")
    }

    // MARK: - Claude status line

    func testConfiguratorWrapsExistingStatusLineAndRestoresIt() throws {
        let settings = try temporaryDirectory().appendingPathComponent("settings.json")
        let original = #"jq -r '"[\(.model.display_name)] \(.context_window.used_percentage // 0)% context"'"#
        let json = try JSONSerialization.data(withJSONObject: [
            "model": "opus",
            "statusLine": ["type": "command", "command": original, "padding": 2],
        ])
        try json.write(to: settings)

        let configurator = ClaudeStatusLineConfigurator(
            settingsFile: settings,
            executableURL: URL(fileURLWithPath: "/Applications/Limita.app/Contents/MacOS/Limita")
        )
        XCTAssertEqual(try configurator.status(), .foreign(command: original))
        XCTAssertEqual(try configurator.install(), .wrapped)
        XCTAssertEqual(
            try configurator.status(),
            .installed(executablePath: "/Applications/Limita.app/Contents/MacOS/Limita", wrapped: original)
        )
        XCTAssertEqual(try configurator.install(), .alreadyConfigured)

        let installed = try settingsObject(settings)
        XCTAssertEqual(installed["model"] as? String, "opus")
        XCTAssertEqual((installed["statusLine"] as? [String: Any])?["padding"] as? Int, 2)
        XCTAssertTrue(FileManager.default.fileExists(atPath: settings.path + ".limita-backup"))

        try configurator.uninstall()
        XCTAssertEqual(try configurator.status(), .foreign(command: original))
        XCTAssertEqual((try settingsObject(settings)["statusLine"] as? [String: Any])?["padding"] as? Int, 2)
    }

    func testConfiguratorInstallsAloneAndUninstallRemovesIt() throws {
        let settings = try temporaryDirectory().appendingPathComponent("settings.json")
        let configurator = ClaudeStatusLineConfigurator(
            settingsFile: settings,
            executableURL: URL(fileURLWithPath: "/Applications/Lim'ita.app/Contents/MacOS/Limita")
        )
        XCTAssertEqual(try configurator.install(), .installed)
        XCTAssertEqual(
            try configurator.status(),
            .installed(executablePath: "/Applications/Lim'ita.app/Contents/MacOS/Limita", wrapped: nil)
        )
        try configurator.uninstall()
        XCTAssertEqual(try configurator.status(), .notConfigured)
        XCTAssertNil(try settingsObject(settings)["statusLine"])
    }

    func testConfiguratorUpdatesPathOfMovedApp() throws {
        let settings = try temporaryDirectory().appendingPathComponent("settings.json")
        let old = ClaudeStatusLineConfigurator(settingsFile: settings, executableURL: URL(fileURLWithPath: "/old/Limita"))
        let new = ClaudeStatusLineConfigurator(settingsFile: settings, executableURL: URL(fileURLWithPath: "/Applications/Limita.app/Contents/MacOS/Limita"))
        XCTAssertEqual(try old.install(), .installed)
        XCTAssertTrue(try new.repairIfNeeded())
        XCTAssertEqual(
            try new.status(),
            .installed(executablePath: "/Applications/Limita.app/Contents/MacOS/Limita", wrapped: nil)
        )
    }

    func testOnlyApplicationsFolderCountsAsStableLocation() {
        func configurator(_ path: String) -> ClaudeStatusLineConfigurator {
            ClaudeStatusLineConfigurator(settingsFile: URL(fileURLWithPath: "/dev/null"), executableURL: URL(fileURLWithPath: path))
        }
        XCTAssertTrue(configurator("/Applications/Limita.app/Contents/MacOS/Limita").isRunningFromStableLocation)
        XCTAssertTrue(configurator(NSHomeDirectory() + "/Applications/Limita.app/Contents/MacOS/Limita").isRunningFromStableLocation)
        XCTAssertFalse(configurator("/private/tmp/dd/Build/Products/Debug/Limita.app/Contents/MacOS/Limita").isRunningFromStableLocation)
        XCTAssertFalse(configurator(NSHomeDirectory() + "/Downloads/Limita.app/Contents/MacOS/Limita").isRunningFromStableLocation)
    }

    func testRepairDoesNotPointHookAtUnstableBuild() throws {
        let settings = try temporaryDirectory().appendingPathComponent("settings.json")
        let old = ClaudeStatusLineConfigurator(settingsFile: settings, executableURL: URL(fileURLWithPath: "/old/Limita"))
        let build = ClaudeStatusLineConfigurator(settingsFile: settings, executableURL: URL(fileURLWithPath: "/tmp/dd/Limita"))
        XCTAssertEqual(try old.install(), .installed)
        XCTAssertFalse(try build.repairIfNeeded())
    }

    func testConfiguratorRejectsNonObjectSettings() throws {
        let settings = try temporaryDirectory().appendingPathComponent("settings.json")
        try Data("[1,2]".utf8).write(to: settings)
        let configurator = ClaudeStatusLineConfigurator(settingsFile: settings, executableURL: URL(fileURLWithPath: "/x"))
        XCTAssertThrowsError(try configurator.install())
        XCTAssertEqual(try String(contentsOf: settings, encoding: .utf8), "[1,2]")
    }

    func testCommandRunsWrappedStatusLineWithSameInput() throws {
        let directory = try temporaryDirectory()
        let cache = directory.appendingPathComponent("claude.json")
        let outputURL = directory.appendingPathComponent("out.txt")
        FileManager.default.createFile(atPath: outputURL.path, contents: nil)
        let output = try FileHandle(forWritingTo: outputURL)

        let input = #"{"model":{"display_name":"Opus"},"rate_limits":{"five_hour":{"used_percentage":12,"resets_at":1893456000}}}"#
        let status = ClaudeStatusLineCommand.run(
            arguments: ["/x/Limita", "--capture-claude-status", "--", #"sed 's/.*display_name":"\([^"]*\)".*/[\1]/'"#],
            input: Data(input.utf8),
            cacheFile: cache,
            output: output
        )
        try output.close()

        XCTAssertEqual(status, 0)
        XCTAssertEqual(try String(contentsOf: outputURL, encoding: .utf8), "[Opus]")
        XCTAssertEqual(ClaudeLimitsReader(cacheFile: cache).read(isConnected: true).snapshot?.fiveHour?.usedPercent, 12)
    }

    func testCommandPrintsSummaryWithoutWrappedStatusLine() throws {
        let directory = try temporaryDirectory()
        let outputURL = directory.appendingPathComponent("out.txt")
        FileManager.default.createFile(atPath: outputURL.path, contents: nil)
        let output = try FileHandle(forWritingTo: outputURL)

        let input = #"{"rate_limits":{"five_hour":{"used_percentage":12.4},"seven_day":{"used_percentage":40}}}"#
        _ = ClaudeStatusLineCommand.run(
            arguments: ["/x/Limita", "--capture-claude-status"],
            input: Data(input.utf8),
            cacheFile: directory.appendingPathComponent("claude.json"),
            output: output
        )
        try output.close()
        XCTAssertEqual(try String(contentsOf: outputURL, encoding: .utf8), "5h 12% · 7d 40%\n")
    }

    func testShellWordsRoundTrip() {
        let words = ["/Applications/My App.app/Limita", "--capture-claude-status", "--", #"jq -r '"\(.a) it's"'"#]
        let command = words.map(ShellWords.quote).joined(separator: " ")
        XCTAssertEqual(ShellWords.split(command), words)
        XCTAssertEqual(ShellWords.split(#"a "b \"c\"" d\ e"#), ["a", #"b "c""#, "d e"])
        XCTAssertNil(ShellWords.split("a 'b"))
    }

    // MARK: - Layout

    func testTriggerIgnoresNotchArea() {
        let layout = PanelLayout(
            screenFrame: CGRect(x: 0, y: 0, width: 1512, height: 982),
            menuBarHeight: 37,
            notchSpan: 660...852
        )
        XCTAssertTrue(layout.isTrigger(CGPoint(x: 200, y: 981)))
        XCTAssertTrue(layout.isTrigger(CGPoint(x: 1400, y: 981)))
        XCTAssertFalse(layout.isTrigger(CGPoint(x: 756, y: 981)))
        XCTAssertFalse(layout.isTrigger(CGPoint(x: 600, y: 981)), "clearance around the notch")
        XCTAssertFalse(layout.isTrigger(CGPoint(x: 200, y: 900)), "not at the edge")
    }

    func testRightHoverAreaUsesNotchClearanceOrScreenMidpoint() {
        let frame = CGRect(x: -1512, y: 120, width: 1512, height: 982)
        let notched = PanelLayout(screenFrame: frame, menuBarHeight: 37, notchSpan: -852 ... -660)
        let external = PanelLayout(screenFrame: frame, menuBarHeight: 24, notchSpan: nil)
        let y = frame.maxY - 1
        XCTAssertTrue(notched.isTrigger(CGPoint(x: -1100, y: y)))
        XCTAssertFalse(notched.isTrigger(CGPoint(x: -1100, y: y), area: .rightOfNotch))
        XCTAssertFalse(notched.isTrigger(CGPoint(x: -615, y: y), area: .rightOfNotch))
        XCTAssertTrue(notched.isTrigger(CGPoint(x: -570, y: y), area: .rightOfNotch))
        XCTAssertFalse(external.isTrigger(CGPoint(x: frame.midX - 1, y: y), area: .rightOfNotch))
        XCTAssertTrue(external.isTrigger(CGPoint(x: frame.midX, y: y), area: .rightOfNotch))
        XCTAssertFalse(external.isTrigger(CGPoint(x: frame.midX, y: y - 10), area: .rightOfNotch))
    }

    func testDashboardSettingsSurviveServiceChanges() throws {
        let suite = "LimitaTests.dashboard." + UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let settings = ServiceSettings(defaults: defaults)
        XCTAssertNil(settings.providersAtOnce)
        XCTAssertEqual(settings.hoverArea, .bothSides)
        settings.providersAtOnce = 2
        settings.hoverArea = .rightOfNotch
        settings.save([.codex])
        XCTAssertEqual(ServiceSettings(defaults: defaults).providersAtOnce, 2)
        XCTAssertEqual(ServiceSettings(defaults: defaults).hoverArea, .rightOfNotch)
        settings.providersAtOnce = nil
        XCTAssertNil(settings.providersAtOnce)
    }

    func testFrameStaysOutOfNotchAndOnScreen() {
        let layout = PanelLayout(
            screenFrame: CGRect(x: 0, y: 0, width: 1512, height: 982),
            menuBarHeight: 37,
            notchSpan: 660...852
        )
        let excluded = layout.excludedSpan!
        let size = CGSize(width: 520, height: 212)

        for anchor in stride(from: CGFloat(0), through: 1512, by: 37) {
            let frame = layout.frame(size: size, anchorX: anchor)
            XCTAssertFalse(frame.maxX > excluded.lowerBound && frame.minX < excluded.upperBound, "overlaps notch at \(anchor)")
            XCTAssertGreaterThanOrEqual(frame.minX, 0)
            XCTAssertLessThanOrEqual(frame.maxX, 1512)
            XCTAssertEqual(frame.maxY, 982 - 37 - PanelLayout.gapBelowMenuBar)
        }
        XCTAssertLessThan(layout.frame(size: size, anchorX: 700).maxX, excluded.lowerBound + 1)
        XCTAssertGreaterThan(layout.frame(size: size, anchorX: 800).minX, excluded.upperBound - 1)
    }

    func testFrameCentresOnAnchorWithoutNotch() {
        let layout = PanelLayout(screenFrame: CGRect(x: 1512, y: 0, width: 1920, height: 1080), menuBarHeight: 24, notchSpan: nil)
        XCTAssertEqual(layout.frame(size: CGSize(width: 200, height: 34), anchorX: 2472).midX, 2472)
        XCTAssertTrue(layout.isTrigger(CGPoint(x: 2472, y: 1079)))
    }

    func testKeyboardDashboardStaysCenteredBelowTheNotchWhenResized() {
        let layout = PanelLayout(
            screenFrame: CGRect(x: -1512, y: 100, width: 1512, height: 982),
            menuBarHeight: 37,
            notchSpan: -852 ... -660
        )

        for size in [CGSize(width: 478, height: 270), CGSize(width: 956, height: 650)] {
            let frame = layout.frame(size: size)
            XCTAssertEqual(frame.midX, -756)
            XCTAssertEqual(frame.maxY, 1039)
            XCTAssertEqual(frame.size, size)
        }
    }

    func testFloatingDashboardCentersInTheVisibleAreaOfItsMonitor() {
        let visible = CGRect(x: -1900, y: 220, width: 1860, height: 1010)
        let size = CGSize(width: 478, height: 650)
        let frame = PanelLayout.centeredFloatingFrame(size: size, visibleFrame: visible)

        XCTAssertEqual(frame.midX, visible.midX)
        XCTAssertEqual(frame.midY, visible.midY)
        XCTAssertEqual(frame.size, size)
    }

    func testPinnedFrameKeepsTheTopLeftCornerOnItsScreen() {
        let laptop = CGRect(x: 0, y: 0, width: 1512, height: 944)
        let external = CGRect(x: 1512, y: 0, width: 1920, height: 1055)
        let size = CGSize(width: 600, height: 300)

        let inside = PanelLayout.pinnedFrame(size: size, topLeft: CGPoint(x: 100, y: 800), visibleFrames: [laptop, external])
        XCTAssertEqual(inside, CGRect(x: 100, y: 500, width: 600, height: 300), "left where it was put")

        let pastRight = PanelLayout.pinnedFrame(size: size, topLeft: CGPoint(x: 3300, y: 1200), visibleFrames: [laptop, external])
        XCTAssertEqual(pastRight, CGRect(x: 2832, y: 755, width: 600, height: 300), "pulled back onto the nearest screen")

        let tooLow = PanelLayout.pinnedFrame(size: size, topLeft: CGPoint(x: 100, y: 100), visibleFrames: [laptop])
        XCTAssertEqual(tooLow.minY, 0, "the bottom stays on screen")

        let screenGone = PanelLayout.pinnedFrame(size: size, topLeft: CGPoint(x: 2500, y: 900), visibleFrames: [laptop])
        XCTAssertTrue(laptop.contains(screenGone), "a disconnected monitor's window moves to the one left")

        let huge = PanelLayout.pinnedFrame(size: CGSize(width: 2000, height: 1200), topLeft: CGPoint(x: 400, y: 500), visibleFrames: [laptop])
        XCTAssertEqual(CGPoint(x: huge.minX, y: huge.maxY), CGPoint(x: 0, y: 944), "too big: the top-left corner stays visible")
    }

    // MARK: - Connected services

    func testFloatingWindowIsOffUntilTurnedOnAndRemembersItsCorner() {
        let defaults = UserDefaults(suiteName: "limita-tests-\(UUID().uuidString)")!
        let settings = ServiceSettings(defaults: defaults)
        XCTAssertFalse(settings.floatingEnabled)
        XCTAssertNil(settings.floatingOrigin)

        settings.floatingEnabled = true
        settings.floatingOrigin = CGPoint(x: 1600.5, y: 900)
        let reloaded = ServiceSettings(defaults: defaults)
        XCTAssertTrue(reloaded.floatingEnabled)
        XCTAssertEqual(reloaded.floatingOrigin, CGPoint(x: 1600.5, y: 900))

        reloaded.save([.claude])
        XCTAssertTrue(reloaded.floatingEnabled, "saving services keeps the floating choice")
    }

    func testHolidaySeasonRunsFromDecemberToMidJanuary() {
        let calendar = HolidaySeason.localGregorian
        func inSeason(_ year: Int, _ month: Int, _ day: Int, _ hour: Int = 0) -> Bool {
            HolidaySeason.contains(calendar.date(from: DateComponents(year: year, month: month, day: day, hour: hour))!)
        }
        XCTAssertFalse(inSeason(2026, 11, 30, 23))
        XCTAssertTrue(inSeason(2026, 12, 1))
        XCTAssertTrue(inSeason(2026, 12, 31, 23))
        XCTAssertTrue(inSeason(2027, 1, 14, 23))
        XCTAssertFalse(inSeason(2027, 1, 15))
        XCTAssertFalse(inSeason(2027, 7, 1))
    }

    func testHolidayDecorIsOnUntilTurnedOff() {
        let defaults = UserDefaults(suiteName: "limita-tests-\(UUID().uuidString)")!
        let settings = ServiceSettings(defaults: defaults)
        XCTAssertTrue(settings.holidayDecorEnabled)
        settings.holidayDecorEnabled = false
        settings.save([.claude])
        XCTAssertFalse(ServiceSettings(defaults: defaults).holidayDecorEnabled, "saving services keeps the choice")
    }

    func testHiddenFocusIsRevealedByTabAndNeverPressed() {
        func key(_ code: Int, _ flags: NSEvent.ModifierFlags = []) -> HiddenFocusKey? {
            HiddenFocusKey.resolve(key: UInt16(code), modifiers: flags)
        }
        XCTAssertEqual(key(kVK_Tab), .reveal)
        XCTAssertEqual(key(kVK_Tab, .shift), .reveal)
        XCTAssertNil(key(kVK_Tab, .control))
        XCTAssertEqual(key(kVK_Space), .press)
        XCTAssertEqual(key(kVK_Return), .press)
        XCTAssertNil(key(kVK_LeftArrow))
    }

    func testSnowStaysInsideThePanelAndIsRepeatable() {
        for time in [0, 12.5, 820_000_000] {
            let flakes = Snow.flakes(width: 460, height: 300, time: time)
            XCTAssertEqual(flakes.count, 24)
            XCTAssertEqual(flakes, Snow.flakes(width: 460, height: 300, time: time))
            for flake in flakes {
                XCTAssertTrue((-flake.radius...460 + flake.radius).contains(flake.x))
                XCTAssertTrue((-flake.radius...300 + flake.radius).contains(flake.y))
                XCTAssertLessThanOrEqual(flake.opacity, 0.35)
            }
        }
        XCTAssertEqual(Snow.flakeCount(width: 3000, height: 1000), 70)
        XCTAssertEqual(Snow.depth(at: 0, width: 300), 0)
        for x in 0...300 {
            XCTAssertTrue((0...Double(SnowDrift.height)).contains(Snow.depth(at: Double(x), width: 300)))
        }
    }

    @MainActor
    func testHolidayButtonGetsRoomInTheHeader() {
        let notice = PrimeTimeNotice(active: [.claude], connected: [.claude])!
        let plain = ExpandedView.headerWidth(primeTime: notice)
        XCTAssertGreaterThan(ExpandedView.headerWidth(primeTime: notice, holidayButton: true), plain)
        XCTAssertGreaterThanOrEqual(
            BezelPanelController.expandedSize(services: 1, holidayButton: true).width,
            ExpandedView.headerWidth(primeTime: nil, holidayButton: true).rounded(.up)
        )
    }

    func testServiceSettingsDetectOnceThenKeepChoice() {
        let defaults = UserDefaults(suiteName: "limita-tests-\(UUID().uuidString)")!
        let settings = ServiceSettings(defaults: defaults)
        var detections = 0
        XCTAssertEqual(settings.load { detections += 1; return [.codex] }, [.codex])
        XCTAssertEqual(settings.load { detections += 1; return [.claude, .codex] }, [.codex], "detection runs only once")
        XCTAssertEqual(detections, 1)

        settings.save([])
        XCTAssertEqual(settings.load { [.claude] }, [], "an empty choice is kept, not re-detected")
    }

    func testDetectInstalledUsesCLIOrConfigFolder() throws {
        let home = try temporaryDirectory()
        XCTAssertEqual(ServiceSettings.detectInstalled(home: home, findCLI: { _ in nil }), [])

        try FileManager.default.createDirectory(at: home.appendingPathComponent(".claude"), withIntermediateDirectories: true)
        XCTAssertEqual(ServiceSettings.detectInstalled(home: home, findCLI: { _ in nil }), [.claude])

        let withCodex = ServiceSettings.detectInstalled(home: home, findCLI: { $0 == "codex" ? URL(fileURLWithPath: "/x/codex") : nil })
        XCTAssertEqual(withCodex, [.claude, .codex])
    }

    @MainActor
    func testConnectAndDisconnectPersistAndKeepClaudeFirst() throws {
        let root = try temporaryDirectory()
        let suite = "limita-tests-\(UUID().uuidString)"
        let settingsFile = root.appendingPathComponent("settings.json")
        func makeStore() -> LimitsStore {
            var codex = CodexLiveClient()
            codex.findExecutable = { nil }
            var claude = ClaudeLiveClient()
            claude.login = { _ in throw ClaudeLiveClient.FetchError(message: "no token in tests") }
            return LimitsStore(
                codexReader: CodexLimitsReader(sessionsDirectory: root, archivedSessionsDirectory: root),
                claudeReader: ClaudeLimitsReader(cacheFile: root.appendingPathComponent("claude.json")),
                codexLive: codex,
                claudeLive: claude,
                configurator: ClaudeStatusLineConfigurator(
                    settingsFile: settingsFile,
                    executableURL: URL(fileURLWithPath: "/Applications/Limita.app/Contents/MacOS/Limita")
                ),
                settings: ServiceSettings(defaults: UserDefaults(suiteName: suite)!),
                resets: ResetWatcher(notifier: RecordingNotifier(), defaults: UserDefaults(suiteName: suite)!,
                                     feedURL: { _ in URL(fileURLWithPath: "/dev/null") }),
                detectInstalled: { [] }
            )
        }

        let store = makeStore()
        XCTAssertEqual(store.enabledServices, [])

        store.connect(.codex)
        store.connect(.claude)
        XCTAssertEqual(store.enabledServices, [.claude, .codex], "Claude is always first")
        XCTAssertEqual(try ClaudeStatusLineConfigurator(settingsFile: settingsFile, executableURL: URL(fileURLWithPath: "/x")).status(),
                       .installed(executablePath: "/Applications/Limita.app/Contents/MacOS/Limita", wrapped: nil),
                       "connecting Claude installs the status-line hook")
        XCTAssertEqual(makeStore().enabledServices, [.claude, .codex], "the choice survives a relaunch")

        store.disconnect(.claude)
        XCTAssertEqual(store.enabledServices, [.codex])
        XCTAssertEqual(try ClaudeStatusLineConfigurator(settingsFile: settingsFile, executableURL: URL(fileURLWithPath: "/x")).status(),
                       .notConfigured, "disconnecting Claude removes the hook")
        XCTAssertEqual(makeStore().enabledServices, [.codex])
    }

    func testUpdatedTextNeverSaysInTheFuture() {
        let now = Date(timeIntervalSince1970: 1_000_000)
        XCTAssertEqual(ExpandedView.updatedText(now.addingTimeInterval(0.4), now: now), "just now")
        XCTAssertEqual(ExpandedView.updatedText(now.addingTimeInterval(-3), now: now), "just now")
        XCTAssertEqual(ExpandedView.updatedText(now.addingTimeInterval(-7200), now: now), "2 hours ago")
    }

    @MainActor
    func testPanelSizesFollowConnectedServices() {
        XCTAssertEqual(BezelPanelController.expandedSize(services: 2).width, 2 * BezelPanelController.expandedSize(services: 1).width + 1)
        XCTAssertLessThan(BezelPanelController.pillSize(services: 1).width, BezelPanelController.pillSize(services: 2).width)
        XCTAssertGreaterThan(BezelPanelController.expandedSize(services: 0).width, 0)
    }

    @MainActor
    func testPrimeTimeWidensOnlyNarrowDashboards() {
        let one = BezelPanelController.expandedSize(services: 1)
        let two = BezelPanelController.expandedSize(services: 2)
        let claude = PrimeTimeNotice(active: [.claude], connected: [.claude])
        XCTAssertGreaterThan(BezelPanelController.expandedSize(services: 1, primeTime: claude).width, one.width,
                             "one column is too narrow for the two-line badge")
        let both = PrimeTimeNotice(active: [.claude, .codex], connected: [.claude, .codex])
        XCTAssertEqual(BezelPanelController.expandedSize(services: 2, primeTime: both).width, two.width,
                       "two columns already fit the badge")
    }

    func testPrimeTimeNoticeNamesTheServiceInPeakHours() throws {
        XCTAssertNil(PrimeTimeNotice(active: [], connected: [.claude, .codex]))

        let alone = try XCTUnwrap(PrimeTimeNotice(active: [.claude], connected: [.claude]))
        XCTAssertNil(alone.strong, "nothing to tell apart with one service")
        XCTAssertEqual(alone.firstLine, "CLAUDE PEAK HOURS")
        XCTAssertEqual(alone.detail, "USAGE LIMITS RUN OUT FASTER")

        let one = try XCTUnwrap(PrimeTimeNotice(active: [.codex], connected: [.claude, .codex]))
        XCTAssertEqual(one.strong, "CODEX", "bold when another service is connected")
        XCTAssertEqual(one.firstLine, "CODEX PEAK HOURS")

        let both = try XCTUnwrap(PrimeTimeNotice(active: [.claude, .codex], connected: [.claude, .codex]))
        XCTAssertNil(both.strong)
        XCTAssertEqual(both.firstLine, "PEAK HOURS FOR ALL PROVIDERS")
    }

    // MARK: - Prime time

    private func pacific(_ text: String) -> Date {
        let formatter = ISO8601DateFormatter()
        formatter.timeZone = TimeZone(identifier: "America/Los_Angeles")
        formatter.formatOptions = [.withFullDate, .withTime, .withColonSeparatorInTime, .withDashSeparatorInDate]
        return formatter.date(from: text)!
    }

    func testClaudePrimeTimeIsWeekdayMorningsPacific() throws {
        let window = try XCTUnwrap(Service.claude.primeTime)
        XCTAssertFalse(window.contains(pacific("2026-10-07T04:59:00")))
        XCTAssertTrue(window.contains(pacific("2026-10-07T05:00:00")), "Wednesday")
        XCTAssertTrue(window.contains(pacific("2026-10-07T10:59:00")))
        XCTAssertFalse(window.contains(pacific("2026-10-07T11:00:00")))
        XCTAssertFalse(window.contains(pacific("2026-10-10T06:00:00")), "Saturday")
        XCTAssertFalse(window.contains(pacific("2026-10-11T06:00:00")), "Sunday")
        XCTAssertTrue(window.contains(pacific("2026-10-12T06:00:00")), "Monday")
    }

    func testPrimeTimeFollowsDaylightSaving() throws {
        let window = try XCTUnwrap(Service.claude.primeTime)
        let utc = ISO8601DateFormatter()
        // PDT (UTC-7): 5 AM is 12:00 UTC. PST (UTC-8) after 1 November: 13:00 UTC.
        XCTAssertTrue(window.contains(utc.date(from: "2026-10-30T12:30:00Z")!))
        XCTAssertFalse(window.contains(utc.date(from: "2026-11-02T12:30:00Z")!))
        XCTAssertTrue(window.contains(utc.date(from: "2026-11-02T13:30:00Z")!))
    }

    func testPrimeTimeNextChange() throws {
        let window = try XCTUnwrap(Service.claude.primeTime)
        XCTAssertEqual(window.nextChange(after: pacific("2026-10-07T04:00:00")), pacific("2026-10-07T05:00:00"))
        XCTAssertEqual(window.nextChange(after: pacific("2026-10-07T05:00:00")), pacific("2026-10-07T11:00:00"))
        XCTAssertEqual(window.nextChange(after: pacific("2026-10-07T12:00:00")), pacific("2026-10-08T05:00:00"))
    }

    func testPrimeTimeSpriteSheetMatchesTheCutter() throws {
        let url = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("Limita/Resources/prime-time.webp")
        let source = try XCTUnwrap(CGImageSourceCreateWithURL(url as CFURL, nil))
        let sheet = try XCTUnwrap(CGImageSourceCreateImageAtIndex(source, 0, nil))
        let rows = (PrimeTimeSprite.frameCount + PrimeTimeSprite.columns - 1) / PrimeTimeSprite.columns
        XCTAssertEqual(sheet.width, PrimeTimeSprite.columns * PrimeTimeSprite.framePixels)
        XCTAssertEqual(sheet.height, rows * PrimeTimeSprite.framePixels)
        XCTAssertEqual(PrimeTimeSprite.cut(sheet).count, PrimeTimeSprite.frameCount)

        // Each frame is the matching cell of the sheet, not flipped or shifted.
        let frames = PrimeTimeSprite.cutFrames(sheet)
        let size = PrimeTimeSprite.framePixels
        for index in [0, 15, PrimeTimeSprite.frameCount - 1] {
            let rect = CGRect(
                x: (index % PrimeTimeSprite.columns) * size,
                y: (index / PrimeTimeSprite.columns) * size,
                width: size,
                height: size
            )
            let expected = try XCTUnwrap(sheet.cropping(to: rect))
            XCTAssertEqual(frames[index].width, size)
            XCTAssertEqual(frames[index].height, size)
            XCTAssertEqual(pixels(of: frames[index]), pixels(of: expected), "frame \(index)")
        }
    }

    private func pixels(of image: CGImage) -> [UInt8] {
        var bytes = [UInt8](repeating: 0, count: image.width * image.height * 4)
        bytes.withUnsafeMutableBytes { buffer in
            let context = CGContext(
                data: buffer.baseAddress,
                width: image.width,
                height: image.height,
                bitsPerComponent: 8,
                bytesPerRow: image.width * 4,
                space: CGColorSpace(name: CGColorSpace.sRGB)!,
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            )
            context?.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
        }
        return bytes
    }

    func testCodexPrimeTimeIsWeekdaysUTC() throws {
        let window = try XCTUnwrap(Service.codex.primeTime)
        let utc = ISO8601DateFormatter()
        XCTAssertFalse(window.contains(utc.date(from: "2026-10-07T11:59:00Z")!))
        XCTAssertTrue(window.contains(utc.date(from: "2026-10-07T12:00:00Z")!), "Wednesday")
        XCTAssertTrue(window.contains(utc.date(from: "2026-10-07T17:59:00Z")!))
        XCTAssertFalse(window.contains(utc.date(from: "2026-10-07T18:00:00Z")!))
        XCTAssertFalse(window.contains(utc.date(from: "2026-10-10T13:00:00Z")!), "Saturday")
        XCTAssertEqual(window.nextChange(after: utc.date(from: "2026-10-07T13:00:00Z")!), utc.date(from: "2026-10-07T18:00:00Z")!)
    }

    // MARK: - Claude login errors

    func testKeychainStatusesMapToSpecificMessages() {
        XCTAssertNil(ClaudeLiveClient.keychainError(errSecItemNotFound), "missing item means not signed in, handled elsewhere")
        XCTAssertTrue(ClaudeLiveClient.keychainError(errSecUserCanceled)?.message.contains("denied") ?? false)
        XCTAssertTrue(ClaudeLiveClient.keychainError(-99)?.message.contains("-99") ?? false)
    }

    func testExpiredTokenSaysWhen() {
        let now = Date(timeIntervalSince1970: 1_800_000_000)
        let expired = #"{"claudeAiOauth":{"accessToken":"t","expiresAt":\#((now.timeIntervalSince1970 - 3 * 3600) * 1000)}}"#
        XCTAssertThrowsError(try ClaudeLiveClient.login(fromCredentials: Data(expired.utf8), now: now)) { error in
            XCTAssertTrue(error.localizedDescription.contains("3 hours ago"), error.localizedDescription)
        }
        let valid = #"{"claudeAiOauth":{"accessToken":"t","expiresAt":\#((now.timeIntervalSince1970 + 60) * 1000)}}"#
        XCTAssertEqual(try ClaudeLiveClient.login(fromCredentials: Data(valid.utf8), now: now), .init(accessToken: "t", plan: nil))
    }

    func testPlanNameComesFromTheLogin() throws {
        let now = Date(timeIntervalSince1970: 1_800_000_000)
        let max = #"{"claudeAiOauth":{"accessToken":"t","subscriptionType":"max","rateLimitTier":"default_claude_max_20x"}}"#
        XCTAssertEqual(try ClaudeLiveClient.login(fromCredentials: Data(max.utf8), now: now).plan, "Ultra")
        XCTAssertEqual(ClaudeLiveClient.planName(subscription: "pro", tier: "default_claude_ai"), "Pro")
        XCTAssertEqual(ClaudeLiveClient.planName(subscription: "max", tier: "default_claude_max_5x"), "Max")
        XCTAssertEqual(ClaudeLiveClient.planName(subscription: "max", tier: nil), "Max")
        XCTAssertEqual(ClaudeLiveClient.planName(subscription: "ultra", tier: "default_claude_ultra"), "Ultra")
        XCTAssertEqual(ClaudeLiveClient.planName(subscription: "team", tier: "default_claude_max_5x"), "Team X5")
        XCTAssertNil(ClaudeLiveClient.planName(subscription: nil, tier: "default_claude_max_5x"))

        let profile = #"{"account":{},"organization":{"organization_type":"claude_max","rate_limit_tier":"default_claude_max_5x"}}"#
        XCTAssertEqual(ClaudeLiveClient.plan(fromProfile: Data(profile.utf8)), "Max")
        XCTAssertNil(ClaudeLiveClient.plan(fromProfile: Data("{}".utf8)))
    }

    // MARK: - Terminal snapshot

    func testTerminalSnapshotMirrorsTheDashboard() throws {
        let now = Date(timeIntervalSince1970: 1_893_456_000)
        let window = LimitWindow(usedPercent: 42, resetsAt: now.addingTimeInterval(3600))
        let states: [Service: ServiceState] = [
            .claude: .fresh(LimitSnapshot(fiveHour: window, sevenDay: nil, capturedAt: now)),
            .codex: .unavailable(reason: "Codex has not run yet"),
        ]
        let snapshot = TerminalSnapshot(
            services: [.claude, .codex], states: { states[$0]! }, primeTime: [.claude],
            staleAfter: { $0 == .claude ? ClaudeLimitsReader.staleAfter : CodexLimitsReader.staleAfter }
        )
        let url = try temporaryDirectory().appendingPathComponent("snapshot.json")
        try snapshot.write(to: url)

        let json = try settingsObject(url)
        XCTAssertEqual(json["version"] as? Int, 1)
        let services = try XCTUnwrap(json["services"] as? [[String: Any]])
        XCTAssertEqual(services.map { $0["id"] as? String }, ["claude", "codex"])
        XCTAssertEqual(services[0]["meaning"] as? String, "used")
        XCTAssertEqual(services[0]["status"] as? String, "fresh")
        XCTAssertEqual(services[0]["primeTime"] as? Bool, true)
        XCTAssertEqual(services[0]["staleAfter"] as? Double, ClaudeLimitsReader.staleAfter)
        XCTAssertEqual(services[0]["capturedAt"] as? String, "2030-01-01T00:00:00Z")
        let fiveHour = try XCTUnwrap(services[0]["fiveHour"] as? [String: Any])
        XCTAssertEqual(fiveHour["usedPercent"] as? Double, 42)
        XCTAssertEqual(fiveHour["resetsAt"] as? String, "2030-01-01T01:00:00Z")
        XCTAssertEqual(services[1]["meaning"] as? String, "left")
        XCTAssertEqual(services[1]["status"] as? String, "unavailable")
        XCTAssertEqual(services[1]["reason"] as? String, "Codex has not run yet")

        TerminalSnapshot.remove(at: url)
        XCTAssertFalse(FileManager.default.fileExists(atPath: url.path))
    }

    // MARK: - Helpers

    private func settingsObject(_ url: URL) throws -> [String: Any] {
        try JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any] ?? [:]
    }

    // MARK: - Activity

    private var moscow: Calendar {
        var calendar = Calendar.activity
        calendar.timeZone = TimeZone(identifier: "Europe/Moscow")!
        return calendar
    }

    /// Monday, 19 October 2026, 15:00 in Moscow.
    private var monday: Date {
        moscow.date(from: DateComponents(year: 2026, month: 10, day: 19, hour: 15))!
    }

    func testActivityLevelsSplitActiveDaysIntoQuarters() {
        let active = [10, 20, 30, 40]
        XCTAssertEqual(active.map { ActivityGrid.level($0, active: active) }, [1, 2, 3, 4])
        XCTAssertEqual(ActivityGrid.level(0, active: active), 0)
        // The busiest day is always the darkest, even when it is the only one.
        XCTAssertEqual(ActivityGrid.level(5, active: [5]), 4)
        XCTAssertEqual([1, 1_000_000].map { ActivityGrid.level($0, active: [1, 1_000_000]) }, [2, 4])
    }

    func testActivityWeekIsTheLastSevenDaysInARow() {
        let grid = ActivityGrid(days: ["2026-10-13": DayStats(tokens: 5)], period: .week, today: monday, calendar: moscow)
        XCTAssertEqual(grid.layout, .row)
        XCTAssertEqual(grid.cells.map { $0.map { $0?.key } }, [[
            "2026-10-13", "2026-10-14", "2026-10-15", "2026-10-16", "2026-10-17", "2026-10-18", "2026-10-19",
        ]])
        XCTAssertEqual(grid.columnLabels.first, "Tue 13")
        XCTAssertEqual(grid.cells[0][0]?.level, 4)
    }

    func testActivityMonthIsFiveCalendarWeeksFromMonday() throws {
        let grid = ActivityGrid(days: [:], period: .month, today: monday, calendar: moscow)
        XCTAssertEqual(grid.layout, .calendar)
        XCTAssertEqual(grid.rows, 5)
        XCTAssertEqual(grid.cells[0][0]?.key, "2026-09-21")
        let last = try XCTUnwrap(grid.cells.last)
        XCTAssertEqual(last[0]?.key, "2026-10-19")
        XCTAssertNil(last[1])
        XCTAssertEqual(grid.columnLabels.first, "Mon")
    }

    func testActivityAllStartsAtTheFirstSavedWeekWithinHalfAYear() throws {
        let recent = ActivityGrid(days: ["2026-10-16": DayStats(tokens: 1)], period: .all, today: monday, calendar: moscow)
        XCTAssertEqual(recent.layout, .weeks)
        XCTAssertEqual(recent.rows, 7)
        XCTAssertEqual(recent.columns, ActivityGrid.minWeeks)
        XCTAssertEqual(recent.rowLabels, ["Mon", nil, "Wed", nil, "Fri", nil, nil])
        let lastWeek = recent.cells.map { $0.last! }
        XCTAssertEqual(lastWeek[0]?.key, "2026-10-19")
        XCTAssertNil(lastWeek[1])

        XCTAssertEqual(recent.cells[0][0]?.key, "2026-06-22")

        let fiveMonths = ActivityGrid(days: ["2026-05-20": DayStats(tokens: 1)], period: .all, today: monday, calendar: moscow)
        XCTAssertEqual(fiveMonths.columns, 23)
        XCTAssertEqual(fiveMonths.cells[0][0]?.key, "2026-05-18")

        let old = ActivityGrid(days: ["2025-01-01": DayStats(tokens: 1)], period: .all, today: monday, calendar: moscow)
        XCTAssertEqual(old.columns, ActivityGrid.maxWeeks)
        XCTAssertEqual(old.summary.tokens, 0, "days before the first week are not counted")
    }

    func testActivityAllUsesVisibleWeekCount() {
        let days = ["2026-08-31": DayStats(tokens: 12), "2026-10-19": DayStats(tokens: 7)]
        let narrow = ActivityGrid(days: days, period: .all, today: monday, calendar: moscow, visibleWeeks: 4)
        let wide = ActivityGrid(days: days, period: .all, today: monday, calendar: moscow, visibleWeeks: 12)
        XCTAssertEqual(narrow.columns, 4)
        XCTAssertEqual(wide.columns, 12)
        XCTAssertEqual(narrow.cells[0].last!?.key, "2026-10-19")
        XCTAssertEqual(wide.cells[0].last!?.key, "2026-10-19")
        XCTAssertEqual(narrow.summary.tokens, 7)
        XCTAssertEqual(wide.summary.tokens, 19)
    }

    func testActivitySummaryCountsThePeriod() {
        var sunday = DayStats(tokens: 300)
        sunday.input = 10
        sunday.output = 40
        sunday.cacheWrite = 50
        sunday.cacheRead = 200
        sunday.messages = 4
        sunday.models = ["claude-opus-5-5": 250, "claude-sonnet-5-5": 50]
        sunday.hours[15] = 4
        sunday.hours[9] = 1
        var saturday = DayStats(tokens: 100)
        saturday.cacheRead = 100
        saturday.messages = 2
        saturday.models = ["claude-sonnet-5-5": 100]
        saturday.hours[9] = 2
        let days = ["2026-10-17": saturday, "2026-10-18": sunday, "2026-09-01": DayStats(tokens: 999)]
        let summary = ActivityGrid(days: days, period: .week, today: monday, calendar: moscow).summary

        XCTAssertEqual(summary.tokens, 400)
        XCTAssertEqual(summary.usage, TokenUsage(input: 10, output: 40, cacheWrite: 50, cacheRead: 300))
        XCTAssertEqual(summary.favoriteModel, "Opus 5.5")
        XCTAssertEqual(summary.messages, 6)
        XCTAssertEqual(summary.peakHourText, "15:00")
    }

    func testUpdateVersionsCompareNumberByNumber() {
        XCTAssertTrue(AppUpdater.isVersion("0.10.0", newerThan: "0.9.3"))
        XCTAssertTrue(AppUpdater.isVersion("0.13", newerThan: "0.12.1"))
        XCTAssertTrue(AppUpdater.isVersion("1.0.0", newerThan: "0.99.99"))
        XCTAssertFalse(AppUpdater.isVersion("0.12.1", newerThan: "0.12.1"))
        XCTAssertFalse(AppUpdater.isVersion("0.12.0", newerThan: "0.12.1"))
        XCTAssertFalse(AppUpdater.isVersion("0.12", newerThan: "0.12.0"))
    }

    func testUpdateFeedNeedsTheDMGAndItsSignature() throws {
        func feed(_ assets: [String], tag: String = "v0.13.0", prerelease: Bool = false) -> Data {
            let list = assets.map { #"{"name":"\#($0)","browser_download_url":"https://example.com/\#($0)"}"# }
            return Data(#"{"tag_name":"\#(tag)","html_url":"https://example.com/r","prerelease":\#(prerelease),"assets":[\#(list.joined(separator: ","))]}"#.utf8)
        }
        let release = try XCTUnwrap(AppUpdater.release(fromFeed: feed(["Limita-0.13.0.dmg", "Limita-0.13.0.dmg.sig", "Limita_0.13.0_x64-setup.exe"])))
        XCTAssertEqual(release.version, "0.13.0")
        XCTAssertEqual(release.dmg.lastPathComponent, "Limita-0.13.0.dmg")
        XCTAssertEqual(release.signature.lastPathComponent, "Limita-0.13.0.dmg.sig")
        // Releases from before auto-update have no signature.
        XCTAssertNil(try AppUpdater.release(fromFeed: feed(["Limita-0.13.0.dmg"])))
        XCTAssertNil(try AppUpdater.release(fromFeed: feed(["Limita-0.12.1.dmg", "Limita-0.12.1.dmg.sig"])))
        XCTAssertNil(try AppUpdater.release(fromFeed: feed(["Limita-0.13.0.dmg", "Limita-0.13.0.dmg.sig"], prerelease: true)))
    }

    func testUpdateSignatureIsChecked() throws {
        let key = Curve25519.Signing.PrivateKey()
        let publicKey = key.publicKey.rawRepresentation.base64EncodedString()
        let data = Data("Limita.dmg".utf8)
        let signature = try key.signature(for: data)
        XCTAssertTrue(AppUpdater.verify(data, signature: signature, publicKey: publicKey))
        XCTAssertFalse(AppUpdater.verify(Data("tampered".utf8), signature: signature, publicKey: publicKey))
        XCTAssertFalse(AppUpdater.verify(data, signature: signature))
    }

    func testUpdateIsNotInstalledOverAReadOnlyCopy() {
        XCTAssertFalse(AppUpdater.canReplace(URL(fileURLWithPath: "/private/var/folders/x/AppTranslocation/ABC/d/Limita.app")))
        XCTAssertFalse(AppUpdater.canReplace(URL(fileURLWithPath: "/Volumes/Limita 0.13.0/Limita.app")))
    }

    @MainActor
    func testUpdateButtonWidensTheHeaderOnlyWhenNeeded() {
        let one = BezelPanelController.expandedSize(services: 1)
        let withUpdate = BezelPanelController.expandedSize(services: 1, updateButton: true)
        XCTAssertGreaterThanOrEqual(withUpdate.width, one.width)
        XCTAssertGreaterThanOrEqual(withUpdate.width, ExpandedView.headerWidth(primeTime: nil, updateButton: true).rounded(.up))
    }

    @MainActor
    func testTheUpdateAnnouncementHidesThePeakHoursBadgeOnlyWhereItReachesIt() {
        let notice = PrimeTimeNotice(active: [.claude, .codex], connected: [.claude, .codex])!
        let narrow = BezelPanelController.expandedSize(services: 2, primeTime: notice, updateButton: true).width
        XCTAssertTrue(
            ExpandedView.announcementCoversBadge(notice, version: "0.24.1", headerWidth: narrow, buttonsAfterUpdate: 5),
            "two columns leave too little room right of the centred badge"
        )
        XCTAssertFalse(
            ExpandedView.announcementCoversBadge(notice, version: "0.24.1", headerWidth: 2000, buttonsAfterUpdate: 5),
            "a wide header has room for both"
        )
    }

    func testModelNames() {
        XCTAssertEqual(ActivitySummary.modelName("claude-opus-5-5"), "Opus 5.5")
        XCTAssertEqual(ActivitySummary.modelName("claude-3-5-haiku-20241022"), "Haiku 3.5")
        XCTAssertEqual(ActivitySummary.modelName("claude-sonnet-4-20250514"), "Sonnet 4")
        XCTAssertEqual(ActivitySummary.modelName("gpt-6-sol"), "Sol 6")
        XCTAssertEqual(ActivitySummary.modelName("gpt-5.5-codex"), "Codex 5.5")
        XCTAssertEqual(ActivitySummary.modelName("gpt-5.1-codex-max"), "Codex Max 5.1")
        XCTAssertEqual(ActivitySummary.modelName("gpt-5.5"), "GPT 5.5")
        XCTAssertEqual(ActivitySummary.modelName("gpt-4o-2024-08-06"), "gpt-4o-2024-08-06")
        XCTAssertEqual(ActivitySummary.modelName("o3"), "o3")
    }

    func testTokenFormats() {
        XCTAssertEqual(TokenFormat.count(0), "0")
        XCTAssertEqual(TokenFormat.count(300), "300")
        XCTAssertEqual(TokenFormat.count(12_340), "12,340")
        XCTAssertEqual(TokenFormat.count(12_345_678), "12,345,678")
    }

    func testDayStatsReadsTheOldFormatAndMergesUpwards() throws {
        let old = try JSONDecoder().decode([String: DayStats].self, from: Data(#"{"2026-10-16":42}"#.utf8))
        XCTAssertEqual(old["2026-10-16"], DayStats(tokens: 42))

        var saved = DayStats(tokens: 10)
        saved.cacheRead = 10
        saved.hours[3] = 5
        var scanned = DayStats(tokens: 8)
        scanned.input = 8
        scanned.messages = 2
        scanned.hours[3] = 1
        let merged = saved.merged(with: scanned)
        XCTAssertEqual(merged.tokens, 10)
        XCTAssertEqual(merged.input, 8)
        XCTAssertEqual(merged.cacheRead, 10)
        XCTAssertEqual(merged.messages, 2)
        XCTAssertEqual(merged.hours[3], 5)
    }

    func testActivityReaderCountsClaudeRequestsAndPromptsOnceAcrossFiles() throws {
        let home = try temporaryDirectory()
        let project = home.appendingPathComponent(".claude/projects/-p")
        try FileManager.default.createDirectory(at: project, withIntermediateDirectories: true)
        func reply(_ id: String, _ time: String, _ input: Int) -> String {
            #"{"type":"assistant","sessionId":"s1","requestId":"r\#(id)","timestamp":"\#(time)","message":{"id":"m\#(id)","model":"claude-opus-5-5","usage":{"input_tokens":\#(input),"output_tokens":1,"cache_creation_input_tokens":2,"cache_read_input_tokens":3}}}"#
        }
        let prompt = #"{"type":"user","sessionId":"s1","uuid":"u1","timestamp":"2026-10-16T09:59:00Z","message":{"role":"user","content":"hi"}}"#
        let toolResult = #"{"type":"user","sessionId":"s1","uuid":"u2","timestamp":"2026-10-16T10:00:30Z","message":{"role":"user","content":[{"type":"tool_result","content":"x"}]}}"#
        let original = [prompt, reply("1", "2026-10-16T10:00:00.000Z", 10), toolResult, reply("2", "2026-10-16T23:30:00Z", 20)]
        try Data(original.joined(separator: "\n").utf8).write(to: project.appendingPathComponent("a.jsonl"))
        // A resumed session repeats the prompt and request 1, then adds request 3.
        let resumed = [prompt, reply("1", "2026-10-16T10:00:00.000Z", 10), reply("3", "2026-10-17T09:00:00Z", 30)]
        try Data(resumed.joined(separator: "\n").utf8).write(to: project.appendingPathComponent("b.jsonl"))

        let history = home.appendingPathComponent("activity.json")
        let moscowZone = TimeZone(identifier: "Europe/Moscow")!
        let days = try XCTUnwrap(ActivityReader(home: home, historyURL: history).read([.claude], timeZone: moscowZone)[.claude])
        // 23:30 UTC is already the 17th in Moscow.
        XCTAssertEqual(days.mapValues(\.tokens), ["2026-10-16": 16, "2026-10-17": 62])
        XCTAssertEqual(days["2026-10-16"]?.messages, 2, "the prompt and one reply; tool results are not prompts")
        XCTAssertEqual(days["2026-10-16"]?.hours[12], 1)
        XCTAssertEqual(days["2026-10-16"]?.hours[13], 1)
        XCTAssertEqual(days["2026-10-17"]?.models, ["claude-opus-5-5": 62])
        XCTAssertEqual(days["2026-10-17"]?.input, 50)
        XCTAssertEqual(days["2026-10-17"]?.output, 2)
        XCTAssertEqual(days["2026-10-17"]?.cacheWrite, 4)
        XCTAssertEqual(days["2026-10-17"]?.cacheRead, 6)

        // Deleted transcripts do not lower the saved days.
        try FileManager.default.removeItem(at: project.appendingPathComponent("a.jsonl"))
        let fresh = ActivityReader(home: home, historyURL: history).read([.claude], timeZone: moscowZone)[.claude]
        XCTAssertEqual(fresh?.mapValues(\.tokens), ["2026-10-16": 16, "2026-10-17": 62])
    }

    func testActivityReaderCountsCodexGrowthMessagesAndModel() {
        // Input 100 of which 30 cached, output 20 at first; 200 / 80 cached / 50 later.
        func event(_ time: String, _ input: Int, _ cached: Int, _ output: Int) -> String {
            #"{"timestamp":"\#(time)","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":\#(input),"cached_input_tokens":\#(cached),"output_tokens":\#(output),"total_tokens":\#(input + output)}}}}"#
        }
        let log = [
            #"{"timestamp":"2026-10-16T09:00:00Z","type":"session_meta","payload":{"id":"codex-1"}}"#,
            #"{"timestamp":"2026-10-16T09:00:01Z","type":"turn_context","payload":{"model":"gpt-5.5-codex"}}"#,
            #"{"timestamp":"2026-10-16T09:59:00Z","type":"event_msg","payload":{"type":"user_message","message":"hi"}}"#,
            event("2026-10-16T10:00:00Z", 100, 30, 20),
            event("2026-10-16T10:00:01Z", 100, 30, 20),
            #"{"timestamp":"2026-10-16T10:00:02Z","type":"event_msg","payload":{"type":"agent_message","message":"hello"}}"#,
            #"{"timestamp":"2026-10-16T11:00:00Z","type":"event_msg","payload":{"type":"token_count","info":null}}"#,
            event("2026-10-17T10:00:00Z", 200, 80, 50),
        ].joined(separator: "\n")
        let days = ActivityReader.codexDays(in: Data(log.utf8), clock: LocalClock(timeZone: TimeZone(identifier: "UTC")!))
        XCTAssertEqual(days.mapValues(\.tokens), ["2026-10-16": 120, "2026-10-17": 130])
        XCTAssertEqual(days["2026-10-16"]?.input, 70)
        XCTAssertEqual(days["2026-10-16"]?.cacheRead, 30)
        XCTAssertEqual(days["2026-10-16"]?.output, 20)
        XCTAssertEqual(days["2026-10-17"]?.input, 50)
        XCTAssertEqual(days["2026-10-17"]?.cacheRead, 50)
        XCTAssertEqual(days["2026-10-17"]?.output, 30)
        XCTAssertEqual(days["2026-10-16"]?.messages, 2)
        XCTAssertEqual(days["2026-10-16"]?.models, ["gpt-5.5-codex": 120])
    }

    func testCodexCompletedMessagesAndCacheWrites() {
        let log = [
            #"{"timestamp":"2026-10-16T21:10:00Z","type":"event_msg","payload":{"type":"user_message","message":"hello"}}"#,
            #"{"timestamp":"2026-10-16T21:10:01Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage","id":"u1","content":[{"type":"text","text":"hello"}]}}}"#,
            #"{"timestamp":"2026-10-16T21:11:00Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"a1","content":[{"type":"Text","text":"answer"}]}}}"#,
            #"{"timestamp":"2026-10-16T21:11:01Z","type":"event_msg","payload":{"type":"agent_message","message":"answer"}}"#,
            #"{"timestamp":"2026-10-16T21:12:00Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"a1","content":[{"type":"Text","text":"answer"}]}}}"#,
            #"{"timestamp":"2026-10-16T21:13:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":30,"cache_write_input_tokens":20,"output_tokens":10}}}}"#,
            #"{"timestamp":"2026-10-16T21:14:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":30,"cache_write_input_tokens":20,"output_tokens":10}}}}"#,
            #"{"timestamp":"2026-10-16T21:15:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":200,"cached_input_tokens":50,"cache_write_input_tokens":40,"output_tokens":20}}}}"#,
        ].joined(separator: "\n")
        let days = ActivityReader.codexDays(in: Data(log.utf8), clock: LocalClock(timeZone: TimeZone(secondsFromGMT: 3 * 3600)!))
        let day = days["2026-10-17"]!
        XCTAssertEqual(day.messages, 2)
        XCTAssertEqual(day.hours[0], 2)
        XCTAssertEqual(day.tokens, 220)
        XCTAssertEqual(day.input, 110)
        XCTAssertEqual(day.cacheRead, 50)
        XCTAssertEqual(day.cacheWrite, 40)
        XCTAssertEqual(day.output, 20)
        XCTAssertEqual(ActivitySummary(days: days, keys: ["2026-10-17"]).peakHour, 0)
        XCTAssertEqual(ActivityReader.merge(days, days)["2026-10-17"]?.cacheWrite, 40)
        var old = day
        old.input += old.cacheWrite
        old.cacheWrite = 0
        let scanned = ActivityReader.CodexFile(days: days, naive: days)
        let restored = ActivityReader.merge(["2026-10-17": old], codex: scanned)["2026-10-17"]!
        XCTAssertEqual(restored.input + restored.output + restored.cacheRead + restored.cacheWrite, restored.tokens)
    }

    /// Made-up logs that the Rust tests read too: both apps must get the same numbers.
    private func codexFixtures() throws -> URL {
        let logs = URL(fileURLWithPath: #filePath).appendingPathComponent("../../../../windows/core/tests/codex").standardizedFileURL
        let home = try temporaryDirectory()
        try FileManager.default.copyItem(at: logs, to: home.appendingPathComponent(".codex"))
        return home
    }

    func testCodexForksDoNotCountTheirParentsAgain() throws {
        let home = try codexFixtures()
        let utc = TimeZone(identifier: "UTC")!
        let history = home.appendingPathComponent("activity.json")
        let scan = ActivityReader(home: home, historyURL: history).scan([.codex], timeZone: utc)
        let days = try XCTUnwrap(scan.days[.codex])

        // The 26th: 3,690 in the parent with its compaction, 4,010 in a fork that points at
        // it, 120 in a subagent. The 27th: 330 and 500 in copied forks.
        XCTAssertEqual(days.mapValues(\.tokens), ["2026-12-20": 1_000, "2026-12-26": 7_820, "2026-12-27": 830])
        let day = try XCTUnwrap(days["2026-12-26"])
        XCTAssertEqual([day.input, day.cacheRead, day.cacheWrite, day.output], [1_900, 5_600, 100, 220])
        XCTAssertEqual(day.models, ["gpt-6-sol": 7_700, "gpt-6-terra": 120])
        XCTAssertEqual([day.messages, day.hours[9], day.hours[11]], [4, 2, 2], "the copied message is the parent's")
        XCTAssertEqual(days["2026-12-27"]?.messages, 1)
        XCTAssertEqual(days["2026-12-20"]?.models, ["gpt-5.5": 1_000])
        XCTAssertEqual(scan.directories, [
            "/p": ["2026-12-26": 7_700, "2026-12-27": 330], "/p/sub": ["2026-12-26": 120],
            "/old": ["2026-12-27": 500], "/z": ["2026-12-20": 1_000],
        ])
        XCTAssertTrue(try String(contentsOf: history, encoding: .utf8).contains(#""counting":1"#))

        // Until Codex has removed the plain log, there are two of the same session. A damaged
        // log and one that was cut off count nothing.
        let archive = home.appendingPathComponent(".codex/archived_sessions")
        let compressed = archive.appendingPathComponent("rollout-2026-12-20T07-00-00-compressed.jsonl.zst")
        let whole = try Data(contentsOf: compressed)
        try Data("not zstd".utf8).write(to: archive.appendingPathComponent("rollout-damaged.jsonl.zst"))
        try whole.dropLast(20).write(to: archive.appendingPathComponent("rollout-cut.jsonl.zst"))
        let again = ActivityReader(home: home, historyURL: home.appendingPathComponent("other.json"))
        XCTAssertEqual(again.read([.codex], timeZone: utc)[.codex], days)
        let total = #"{"timestamp":"2026-12-20T07:01:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":900,"output_tokens":100}}}}"#
        try Data(total.utf8).write(to: compressed.deletingPathExtension())
        XCTAssertEqual(again.read([.codex], timeZone: utc)[.codex]?["2026-12-20"]?.tokens, 1_000)
    }

    func testCodexDaysSavedWithTheOldCountingAreCorrectedOnce() throws {
        let home = try codexFixtures()
        let utc = TimeZone(identifier: "UTC")!
        let history = home.appendingPathComponent("activity.json")
        // Up to 0.30 these logs gave 13,580 and 7,130. A session deleted since had 1,000
        // more, and nothing is left of the 1st.
        try Data(#"{"codex":{"2026-12-01":42,"2026-12-26":14580,"2026-12-27":{"tokens":7130,"input":6000,"models":{"gpt-6-sol":7130}}}}"#.utf8).write(to: history)
        let expected = ["2026-12-01": 42, "2026-12-20": 1_000, "2026-12-26": 8_820, "2026-12-27": 830]

        let reader = ActivityReader(home: home, historyURL: history)
        let days = reader.read([.codex], timeZone: utc)[.codex]
        XCTAssertEqual(days?.mapValues(\.tokens), expected)
        XCTAssertEqual(days?["2026-12-27"]?.models, ["gpt-6-sol": 830])

        // From here on days are only raised again, also when their logs are gone.
        try FileManager.default.removeItem(at: home.appendingPathComponent(".codex"))
        for reader in [reader, ActivityReader(home: home, historyURL: history)] {
            XCTAssertEqual(reader.read([.codex], timeZone: utc)[.codex]?.mapValues(\.tokens), expected)
        }
    }

    func testKeepingTheHistoryReadsOnlyRecentLogs() throws {
        let files = FileManager.default
        let home = try temporaryDirectory()
        let sessions = home.appendingPathComponent(".codex/sessions")
        try files.createDirectory(at: sessions, withIntermediateDirectories: true)
        let utc = TimeZone(identifier: "UTC")!
        func write(_ name: String, day: String, tokens: Int) throws {
            let url = sessions.appendingPathComponent(name)
            let line = #"{"timestamp":"\#(day)T10:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":\#(tokens),"output_tokens":0}}}}"#
            try Data(line.utf8).write(to: url)
            let date = try XCTUnwrap(ISO8601DateFormatter.parseFlexible("\(day)T10:00:01Z"))
            try files.setAttributes([.modificationDate: date], ofItemAtPath: url.path)
        }
        let history = home.appendingPathComponent("activity.json")
        try Data(#"{"codex":{"2026-12-20":{"tokens":5,"counting":1},"2026-12-26":{"tokens":100,"counting":1}}}"#.utf8).write(to: history)
        try write("rollout-old.jsonl", day: "2026-12-20", tokens: 70)
        try write("rollout-last.jsonl", day: "2026-12-26", tokens: 300)
        try write("rollout-new.jsonl", day: "2026-12-27", tokens: 40)

        let reader = ActivityReader(home: home, historyURL: history)
        func tokens(recentOnly: Bool) -> [String: Int]? {
            reader.scan([.codex], timeZone: utc, recentOnly: recentOnly).days[.codex]?.mapValues(\.tokens)
        }
        XCTAssertEqual(tokens(recentOnly: true), ["2026-12-20": 5, "2026-12-26": 300, "2026-12-27": 40], "the old log is not read")
        XCTAssertEqual(tokens(recentOnly: false), ["2026-12-20": 70, "2026-12-26": 300, "2026-12-27": 40])

        // A log under a new name, as after compressing it, must not count twice.
        try files.moveItem(at: sessions.appendingPathComponent("rollout-new.jsonl"), to: sessions.appendingPathComponent("rollout-renamed.jsonl"))
        XCTAssertEqual(tokens(recentOnly: true)?["2026-12-27"], 40)
    }

    /// Real logs do not fit into one piece of the decoder, and neither do their longest lines.
    func testLongCompressedLogs() throws {
        let home = try temporaryDirectory()
        let sessions = home.appendingPathComponent(".codex/sessions")
        try FileManager.default.createDirectory(at: sessions, withIntermediateDirectories: true)
        let output = (0..<400_000).map { String($0 &* 2_654_435_761 % 1_000_003) }.joined()
        var lines = [#"{"timestamp":"2026-12-20T07:00:00Z","type":"response_item","payload":{"output":"\#(output)"}}"#]
        for step in 1...3 {
            lines.append(#"{"timestamp":"2026-12-20T07:0\#(step):00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":\#(step * 100),"output_tokens":0}}}}"#)
            lines.append(step == 2 ? #"{"payload":"\#(String(repeating: "x", count: 20 * 1024 * 1024))"}"# : lines[0])
        }
        let log = sessions.appendingPathComponent("rollout-long.jsonl")
        try Data(lines.joined(separator: "\n").utf8).write(to: log)
        let zstd = "/opt/homebrew/bin/zstd"
        guard FileManager.default.isExecutableFile(atPath: zstd) else { throw XCTSkip("needs the zstd command") }
        let process = try Process.run(URL(fileURLWithPath: zstd), arguments: ["-q", "--rm", log.path])
        process.waitUntilExit()
        XCTAssertFalse(FileManager.default.fileExists(atPath: log.path))
        let reader = ActivityReader(home: home, historyURL: home.appendingPathComponent("activity.json"))
        XCTAssertEqual(reader.read([.codex], timeZone: TimeZone(identifier: "UTC")!)[.codex]?.mapValues(\.tokens), ["2026-12-20": 300])
    }

    // MARK: - Limit resets

    func testCodexForecastReadsTheLastResetAndItsPost() throws {
        let json = """
        {"mode":"model","last_reset_at":"2026-10-25T06:10:01.000Z","probabilities":{"rounded_24h":44},
         "latest_alert":{"id":"1","kind":"reset","state":"confirmed","source_at":"2026-10-25T06:10:01.000Z",
           "url":"https://x.com/thsottiaux/status/1","confirmation_url":null}}
        """
        let event = try XCTUnwrap(ResetFeed.codexForecast(from: Data(json.utf8)))
        XCTAssertEqual(event.service, .codex)
        XCTAssertEqual(event.kind, .global)
        XCTAssertEqual(event.date, ISO8601DateFormatter.parseFlexible("2026-10-25T06:10:01Z"))
        XCTAssertEqual(event.url?.absoluteString, "https://x.com/thsottiaux/status/1")
        XCTAssertEqual(event.source.credit, "DATA: CODEX-RESET.COM")

        // An alert about something else links the site instead.
        let other = """
        {"last_reset_at":"2026-10-25T06:10:01Z","latest_alert":{"kind":"hint","source_at":"2026-10-26T01:00:00Z","url":"https://x.com/a/2"}}
        """
        XCTAssertEqual(ResetFeed.codexForecast(from: Data(other.utf8))?.url?.absoluteString, "https://codex-reset.com")
        XCTAssertNil(ResetFeed.codexForecast(from: Data(#"{"mode":"model"}"#.utf8)), "no reset named")
        XCTAssertNil(ResetFeed.codexForecast(from: Data("not json".utf8)))
        XCTAssertThrowsError(try ResetFeed.parse(Data("<html>Error</html>".utf8), for: .claude), "an error page is a failure, not an empty feed")
        XCTAssertEqual(try ResetFeed.parse(Data(#"{"providers":{}}"#.utf8), for: .claude), [])
    }

    func testClaudeResetsKeepOnlyResetsNewestFirst() throws {
        let json = """
        {"providers":{"claude":{"events":[
          {"id":"1","date":"2026-09-01T18:35:27Z","kind":"reset","scope":"all","note":"Shipped Fable 5.1.","url":"https://x.com/ClaudeDevs/status/1","verification":"curated"},
          {"id":"2","date":"2026-09-05T00:00:00Z","kind":"policy","scope":"paid plans","verification":"curated"},
          {"id":"3","date":"2026-09-22T16:44:06Z","kind":"reset","resetType":"banked","usableUntil":"2026-10-22T23:59:59Z","scope":"Pro, Max + Team","verification":"curated"},
          {"id":"4","date":"2026-10-01T00:00:00Z","kind":"reset"},
          {"id":"5","kind":"reset"},
          {"id":"6","date":"2026-10-02T00:00:00Z","kind":"reset","verification":"provisional"}
        ]},"codex":{"events":[]}},"meta":{"provisionalEventIds":["4"]}}
        """
        let events = ResetFeed.claudeResets(from: Data(json.utf8))
        XCTAssertEqual(events.map(\.id), ["claude-6", "claude-4", "claude-3", "claude-1"], "policies and dateless events are dropped")
        XCTAssertEqual(events.map(\.isProvisional), [true, true, false, false])
        XCTAssertEqual(events[2].kind, .banked(usableUntil: ISO8601DateFormatter.parseFlexible("2026-10-22T23:59:59Z")))
        XCTAssertEqual(events[2].scope, "Pro, Max + Team")
        XCTAssertEqual(events[2].url?.absoluteString, "https://claude-resets.com", "no post: the tracker")
        XCTAssertEqual(events[3].note, "Shipped Fable 5.1.")
        XCTAssertEqual(ResetFeed.claudeResets(from: Data(#"{"providers":{}}"#.utf8)), [])
    }

    func testResetLinesStayFor48HoursOrWhileBankedIsUsable() throws {
        let date = Date(timeIntervalSince1970: 1_800_000_000)
        let day: TimeInterval = 24 * 60 * 60
        let global = ResetEvent(id: "a", service: .codex, kind: .global, date: date, source: .codexReset)
        XCTAssertTrue(global.isShown(at: date.addingTimeInterval(47.9 * 3600)))
        XCTAssertFalse(global.isShown(at: date.addingTimeInterval(48 * 3600)))
        XCTAssertEqual(global.title(at: date.addingTimeInterval(5 * 3600)), "RESET FOR EVERYONE · 5 HOURS AGO")

        let until = try XCTUnwrap(ISO8601DateFormatter.parseFlexible("2026-10-22T23:59:59Z"))
        let banked = ResetEvent(id: "b", service: .claude, kind: .banked(usableUntil: until),
                                date: until.addingTimeInterval(-30 * day), scope: "Pro, Max + Team", source: .claudeResets)
        XCTAssertTrue(banked.isShown(at: until.addingTimeInterval(-1)), "usable for longer than a week")
        XCTAssertFalse(banked.isShown(at: until.addingTimeInterval(1)))
        XCTAssertEqual(banked.title(at: until.addingTimeInterval(-day)), "BANKED RESET · USE BY OCT 22")

        let max = ResetEvent(id: "c", service: .claude, kind: .global, date: date, scope: "Max", source: .claudeResets)
        XCTAssertEqual(max.title(at: date.addingTimeInterval(2 * day)), "RESET FOR MAX · 2 DAYS AGO")
    }

    func testEarlyWeeklyResetNeedsAnEarlyLaterWindowAndLowerUsage() {
        let now = Date(timeIntervalSince1970: 1_800_000_000)
        let hour: TimeInterval = 3600
        let day = 24 * hour
        func mark(_ resetsIn: TimeInterval, _ used: Double) -> ResetWatcher.WeeklyMark {
            .init(resetsAt: now.addingTimeInterval(resetsIn), usedPercent: used, capturedAt: now)
        }
        // Reset two days early: the new week runs from now.
        XCTAssertTrue(ResetWatcher.isEarlyWeeklyReset(previous: mark(2 * day, 60), current: mark(7 * day, 0), now: now))
        // Usage barely moved: not a reset.
        XCTAssertFalse(ResetWatcher.isEarlyWeeklyReset(previous: mark(2 * day, 60), current: mark(7 * day, 57), now: now))
        // The reset time moved by minutes only.
        XCTAssertFalse(ResetWatcher.isEarlyWeeklyReset(previous: mark(2 * day, 60), current: mark(2 * day + 600, 0), now: now))
        // Scheduled: the old reset was due within half an hour, or already passed.
        XCTAssertFalse(ResetWatcher.isEarlyWeeklyReset(previous: mark(10 * 60, 80), current: mark(7 * day, 0), now: now))
        XCTAssertFalse(ResetWatcher.isEarlyWeeklyReset(previous: mark(-hour, 80), current: mark(7 * day - hour, 0), now: now))
    }

    func testEarlyWeeklyResetIgnoresAWrongClock() {
        let real = Date(timeIntervalSince1970: 1_800_000_000)
        let day: TimeInterval = 24 * 3600
        let oldReset = real.addingTimeInterval(-60)
        let previous = ResetWatcher.WeeklyMark(resetsAt: oldReset, usedPercent: 90, capturedAt: real.addingTimeInterval(-600))
        let current = ResetWatcher.WeeklyMark(resetsAt: oldReset.addingTimeInterval(7 * day), usedPercent: 0, capturedAt: real)
        // A scheduled reset seen by a clock two days behind still looks a week apart.
        XCTAssertFalse(ResetWatcher.isEarlyWeeklyReset(previous: previous, current: current, now: real.addingTimeInterval(-2 * day)))
        // A clock that jumped past the old reset reads it as scheduled too.
        let early = ResetWatcher.WeeklyMark(resetsAt: real.addingTimeInterval(5 * day), usedPercent: 0, capturedAt: real)
        let before = ResetWatcher.WeeklyMark(resetsAt: real.addingTimeInterval(day), usedPercent: 70, capturedAt: real)
        XCTAssertFalse(ResetWatcher.isEarlyWeeklyReset(previous: before, current: early, now: real.addingTimeInterval(2 * day)))
    }

    @MainActor
    func testWatcherRecordsFirstAndAnnouncesOnlyNewResets() throws {
        let defaults = UserDefaults(suiteName: "limita-tests-\(UUID().uuidString)")!
        let notifier = RecordingNotifier()
        let now = Date()
        func codex(_ hoursAgo: Double) -> ResetEvent {
            let date = now.addingTimeInterval(-hoursAgo * 3600)
            return ResetEvent(id: "codex-\(Int(date.timeIntervalSince1970))", service: .codex, kind: .global, date: date, source: .codexReset)
        }
        func claude(_ id: String, provisional: Bool = false) -> ResetEvent {
            ResetEvent(id: id, service: .claude, kind: .global, date: now.addingTimeInterval(-3600), source: .claudeResets, isProvisional: provisional)
        }

        let watcher = ResetWatcher(notifier: notifier, defaults: defaults, feedURL: { _ in URL(fileURLWithPath: "/dev/null") })
        watcher.ingest([], for: .claude, now: now)
        XCTAssertNil(watcher.memory.claudeSeen, "an empty feed records nothing, so its first reset is news")
        watcher.ingest([codex(5)], for: .codex, now: now)
        watcher.ingest([claude("a")], for: .claude, now: now)
        XCTAssertEqual(notifier.events, [], "the first look only records")
        XCTAssertEqual(watcher.event(for: .codex, now: now)?.id, codex(5).id, "but the line shows")

        watcher.ingest([codex(5)], for: .codex, now: now)
        watcher.ingest([codex(30)], for: .codex, now: now)
        XCTAssertEqual(notifier.events, [], "the same reset, or a correction back in time")

        watcher.ingest([claude("b", provisional: true), claude("a")], for: .claude, now: now)
        XCTAssertEqual(notifier.events, [], "provisional events are not announced")

        // A relaunch remembers what was seen.
        let relaunched = ResetWatcher(notifier: notifier, defaults: defaults, feedURL: { _ in URL(fileURLWithPath: "/dev/null") })
        relaunched.ingest([codex(1)], for: .codex, now: now)
        relaunched.ingest([claude("b"), claude("a")], for: .claude, now: now)
        relaunched.ingest([claude("b"), claude("a")], for: .claude, now: now)
        XCTAssertEqual(notifier.events.map(\.id), [codex(1).id, "b"])

        relaunched.notificationsEnabled = false
        relaunched.ingest([codex(0)], for: .codex, now: now)
        XCTAssertEqual(notifier.events.count, 2, "turned off in the menu")
        XCTAssertEqual(relaunched.event(for: .codex, now: now)?.id, codex(0).id, "the line shows either way")

        relaunched.notificationsEnabled = true
        relaunched.trackedServices = { [.claude] }
        relaunched.ingest([claude("c")], for: .claude, now: now)
        relaunched.ingest([codex(-0.5)], for: .codex, now: now)
        XCTAssertEqual(notifier.events.map(\.id), [codex(1).id, "b", "c"], "untracked services are not announced")
    }

    @MainActor
    func testWatcherNoticesEarlyWeeklyResetsAndNewCodexCredits() {
        let defaults = UserDefaults(suiteName: "limita-tests-\(UUID().uuidString)")!
        let notifier = RecordingNotifier()
        let watcher = ResetWatcher(notifier: notifier, defaults: defaults, feedURL: { _ in URL(fileURLWithPath: "/dev/null") })
        let now = Date()
        let day: TimeInterval = 24 * 3600
        func snapshot(resetsIn: TimeInterval, used: Double, at time: Date) -> LimitSnapshot {
            LimitSnapshot(fiveHour: nil, sevenDay: LimitWindow(usedPercent: used, resetsAt: time.addingTimeInterval(resetsIn)), capturedAt: time)
        }
        func details(_ resets: Int) -> AccountDetails {
            var details = AccountDetails()
            details.limitResets = resets
            return details
        }

        watcher.observe(.codex, snapshot: snapshot(resetsIn: 3 * day, used: 50, at: now), details: details(1), now: now)
        XCTAssertEqual(notifier.events, [], "first numbers are only recorded")

        // An older snapshot (a stale local file) is ignored.
        watcher.observe(.codex, snapshot: snapshot(resetsIn: 6 * day, used: 0, at: now.addingTimeInterval(-day)), details: nil, now: now)
        XCTAssertEqual(notifier.events, [])

        let later = now.addingTimeInterval(600)
        watcher.observe(.codex, snapshot: snapshot(resetsIn: 7 * day, used: 0, at: later), details: details(2), now: later)
        XCTAssertEqual(notifier.events.map(\.kind), [.earlyWeekly, .newBankedCredit(count: 2)])
        XCTAssertEqual(watcher.memory.local.map(\.kind), [.earlyWeekly, .newBankedCredit(count: 2)], "kept for the line across launches")
        XCTAssertNotNil(watcher.event(for: .codex, now: later))
        XCTAssertNil(watcher.event(for: .codex, now: later.addingTimeInterval(7 * day)), "gone after a week")

        watcher.observe(.codex, snapshot: snapshot(resetsIn: 7 * day, used: 1, at: later), details: details(1), now: later)
        XCTAssertEqual(notifier.events.count, 2, "redeeming a reset is not news")

        // The same reset from the tracker is not announced a second time.
        watcher.ingest([ResetEvent(id: "w", service: .codex, kind: .global, date: now.addingTimeInterval(-3 * day), source: .codexReset)],
                       for: .codex, now: later)
        watcher.ingest([ResetEvent(id: "x", service: .codex, kind: .global, date: later.addingTimeInterval(-300), source: .codexReset)],
                       for: .codex, now: later)
        XCTAssertEqual(notifier.events.count, 2)
    }

    private func temporaryDirectory() throws -> URL {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: url) }
        return url
    }

    private func temporaryFile(contents: String) throws -> URL {
        let directory = try temporaryDirectory()
        let file = directory.appendingPathComponent("fixture.txt")
        try Data(contents.utf8).write(to: file)
        return file
    }
}

@MainActor
private final class RecordingNotifier: ResetNotifying {
    var events: [ResetEvent] = []
    func notify(_ event: ResetEvent) { events.append(event) }
}
