import XCTest
@testable import Limita

final class ProviderTests: XCTestCase {
    func testLocalFakeAPI() async throws {
        try XCTSkipUnless(ProviderClient.isDemo, "Start scripts/fake-api.py and set LIMITA_FAKE_PROVIDERS=1")
        let cases: [(Service, String, String, Int, Bool)] = [
            (.zaiCoding, "demo", "", 3, false),
            (.zaiAPI, "demo-session", "demo", 0, true),
            (.qwenCoding, "", "", 3, false),
            (.qwenToken, "", "", 1, false),
            (.qwenAPI, "", "", 0, true),
            (.openCodeGo, "demo", "", 3, false),
            (.openCodeAPI, "demo", "org_demo", 0, true),
            (.openRouter, "demo-management", "", 0, true),
        ]
        for (service, key, workspace, quotas, billing) in cases {
            let reading = try await ProviderClient.fetch(service, supplied: .init(key: key, workspace: workspace))
            XCTAssertEqual(reading.details.provider?.quotas.count, quotas, service.rawValue)
            if billing {
                XCTAssertGreaterThan(reading.snapshot.balance?.total ?? 0, 0, service.rawValue)
                XCTAssertGreaterThan(reading.details.provider?.history?.days.count ?? 0, 15, service.rawValue)
            }
        }
        let regular = try await ProviderClient.fetch(.openRouter, supplied: .init(key: "demo"))
        XCTAssertNil(regular.snapshot.balance)
        XCTAssertEqual(regular.details.provider?.history?.days.values.first, ["": 0.53])
        let partial = try await ProviderClient.fetch(.openCodeAPI, supplied: .init(key: "demo-partial", workspace: "org_demo"))
        XCTAssertNil(partial.snapshot.balance)
        XCTAssertFalse(partial.details.provider?.history?.days.isEmpty ?? true)
        do {
            _ = try await ProviderClient.fetch(.openCodeGo, supplied: .init(key: "demo-bad"))
            XCTFail("Invalid credentials should be rejected")
        } catch let failure as ProviderClient.Failure {
            XCTAssertEqual(failure.status, 401)
        }
        do {
            _ = try await ProviderClient.fetch(.openCodeGo, supplied: .init(key: "demo-limited"))
            XCTFail("Expected a rate limit")
        } catch let error as ProviderClient.Throttled {
            XCTAssertEqual(error.retryAfter, 15)
        }
        let device = try await ProviderClient.beginOpenCodeSignIn()
        XCTAssertEqual(device.user_code, "DEMO-1234")
        let credentials = try await ProviderClient.finishOpenCodeSignIn(device)
        XCTAssertEqual(credentials.workspace, "org_demo")
    }

    @MainActor
    func testProviderForecastNeedsSevenRecordedDaysAndMatchingCurrency() throws {
        let now = try XCTUnwrap(ISO8601DateFormatter.parseFlexible("2026-11-08T15:30:00Z"))
        var history = SpendHistory(currency: "USD", days: ["2026-11-07": [:], "2026-11-06": ["qwen": 2]])
        let balance = Balance(currency: "USD", total: 8, granted: 0, toppedUp: 0, isAvailable: true)
        let partial = history.summary(at: now, for: .openCodeAPI)
        XCTAssertNil(partial.today)
        XCTAssertEqual(partial.yesterday, 0)
        XCTAssertEqual(partial.month, 2)
        XCTAssertFalse(partial.monthComplete)
        XCTAssertEqual(partial.dailyAverage, 1)
        XCTAssertEqual(partial.topModel, "qwen")
        XCTAssertNil(ExpandedView.providerRunway(balance: balance, history: history, summary: partial, service: .openCodeAPI))

        for day in 1...5 { history.days["2026-11-0\(day)"] = ["glm": 0.3] }
        let complete = history.summary(at: now, for: .openCodeAPI)
        XCTAssertTrue(complete.monthComplete)
        XCTAssertTrue(complete.weekComplete)
        XCTAssertEqual(ExpandedView.providerRunway(balance: balance, history: history, summary: complete, service: .openCodeAPI) ?? 0, 16, accuracy: 0.0001)
        XCTAssertNil(ExpandedView.providerRunway(balance: balance, history: history, summary: complete, service: .qwenAPI))
    }

    func testSpendingUsesTheActivityCalendarAndSummarizesVisibleDates() throws {
        let now = try XCTUnwrap(ISO8601DateFormatter.parseFlexible("2026-11-26T16:00:00Z"))
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(secondsFromGMT: 0)!
        let history = SpendHistory(currency: "USD", days: [
            "2026-11-01": ["outside": 100],
            "2026-11-23": ["glm": 2],
            "2026-11-24": [:],
            "2026-11-25": ["qwen": 4, "Other": 2],
        ])
        let activity = ActivityGrid(days: [:], period: .all, today: now, calendar: calendar, visibleWeeks: 2)
        let spending = ActivityGrid(days: [:], period: .all, today: now, calendar: calendar, visibleWeeks: 2,
                                    spending: history.dailyTotals())
        XCTAssertEqual(spending.cells.map { $0.map { $0?.key } }, activity.cells.map { $0.map { $0?.key } })
        XCTAssertEqual(spending.columnLabels, activity.columnLabels)
        XCTAssertEqual(spending.rowLabels, activity.rowLabels)
        let levels = Dictionary(uniqueKeysWithValues: spending.cells.flatMap { $0.compactMap { $0 } }.map { ($0.key, $0.level) })
        XCTAssertEqual(levels["2026-11-23"], 2)
        XCTAssertEqual(levels["2026-11-24"], 0)
        XCTAssertEqual(levels["2026-11-25"], 4)
        let tiles = Dictionary(uniqueKeysWithValues: history.periodTiles(for: spending))
        XCTAssertEqual(tiles["TOTAL SPENT"], SpendHistory.amount(8, currency: "USD"))
        XCTAssertEqual(tiles["TOP MODEL"], "qwen")
        XCTAssertEqual(tiles["PEAK DAY"], "Nov 25")
        XCTAssertEqual(tiles["ACTIVE DAYS"], "2")
        XCTAssertEqual(tiles["REPORTED DAYS"], "3")
    }

    func testBailianQuotaRatiosAndMissingWindows() {
        let quota = ProviderClient.qwenQuotas([
            "per5Hour": ["percentage": 0.25, "resetTime": 1_800_000_000_000],
            "perWeek": ["percentage": 0],
            "perBillMonth": [:],
        ], coding: true)
        XCTAssertEqual(quota.map(\.shortName), ["5h", "7d"])
        XCTAssertEqual(quota.map(\.window.usedPercent), [25, 0])
        XCTAssertEqual(quota.first?.window.resetsAt, Date(timeIntervalSince1970: 1_800_000_000))
        XCTAssertTrue(ProviderClient.qwenQuotas(["hasQuotaData": false], coding: false).isEmpty)
    }

    func testBillingSeparatesDailyModelCharges() {
        let data: ProviderClient.JSON = [
            "data": [
                "costTotals": ["currency": "USD"],
                "resultByTime": [[
                    "period": "20261124",
                    "total": ["amount": "0.15"],
                    "periodDetails": [["key": "qwen-plus", "amount": "0.10"]],
                ]],
            ],
        ]
        let history = ProviderClient.qwenHistory(data)
        XCTAssertEqual(history?.currency, "USD")
        XCTAssertEqual(history?.days["2026-11-24"]?["qwen-plus"], 0.10)
        XCTAssertEqual(history?.days["2026-11-24"]?["Other"] ?? -1, 0.05, accuracy: 0.000001)
        XCTAssertNil(history?.days["2026-11-23"])
    }

    func testOpenCodeCSVParsesQuotedColumnsAndMicroCents() throws {
        let csv = "day,user,provider,model,cost_micro_cents\r\n2026-11-24,\"Last, First\",opencode,qwen,25000000\r\n2026-11-24,A,opencode-go,qwen,5000000\r\n2026-11-24,A,external,qwen,100000000\r\n"
        let history = try ProviderClient.openCodeHistory(csv)
        XCTAssertEqual(history.days["2026-11-24"]?["qwen"] ?? -1, 0.30, accuracy: 0.000001)
        XCTAssertNil(history.tokens, "an export without token columns must not read as zero tokens")
    }

    func testOpenCodeTokensAddEveryKindOnce() throws {
        let csv = "day,provider,model,input_tokens,output_tokens,cache_read_tokens,cache_write_5m_tokens,cache_write_1h_tokens,cost_micro_cents\n2026-11-24,opencode,qwen,100,20,300,4,5,0\n2026-11-24,zen,qwen,1,1,0,0,0,0\n2026-11-24,external,qwen,999,999,0,0,0,0\n"
        let history = try ProviderClient.openCodeHistory(csv)
        XCTAssertEqual(history.tokens, ["2026-11-24": ["qwen": 431]])
        XCTAssertEqual(SpendingMode.shown(nil, for: history), .tokens)
    }

    func testOpenRouterTokensDoNotCountReasoningTwice() throws {
        let now = try XCTUnwrap(ISO8601DateFormatter.parseFlexible("2026-11-26T16:00:00Z"))
        let row: ProviderClient.JSON = ["date": "2026-11-25", "model": "glm", "usage": 0.1, "prompt_tokens": 50,
                                        "completion_tokens": 125, "reasoning_tokens": 25, "cached_tokens": 10]
        let history = ProviderClient.openRouterHistory([row], now: now)
        XCTAssertEqual(history.tokens?["2026-11-25"], ["glm": 175])
        XCTAssertEqual(history.tokens?["2026-11-24"], [:])
        XCTAssertNil(history.tokens?["2026-11-26"])
        let bare: ProviderClient.JSON = ["date": "2026-11-24", "model": "glm", "usage": 0.1]
        XCTAssertNil(ProviderClient.openRouterHistory([row, bare], now: now).tokens)
    }

    func testZaiCountsOnlyTokenRows() {
        XCTAssertEqual(ProviderClient.zaiTokens(["usageUnit": "token", "tokenType": "CACHE", "usageCount": "1200"]), 1200)
        XCTAssertNil(ProviderClient.zaiTokens(["usageUnit": "time", "usageCount": 3]))
        XCTAssertNil(ProviderClient.zaiTokens(["usageCount": 3]))
    }

    func testTokenHistoryReadsOldFilesAndMergesByDay() throws {
        let old = try JSONDecoder().decode(SpendHistory.self, from: Data(#"{"currency":"USD","days":{"2026-11-23":{"glm":1}},"estimated":false}"#.utf8))
        XCTAssertNil(old.tokens)
        XCTAssertEqual(SpendingMode.available(for: old), [.models, .money])
        XCTAssertEqual(SpendingMode.shown(.tokens, for: old), .money)

        let new = SpendHistory(currency: "USD", days: ["2026-11-24": ["glm": 2]], tokens: ["2026-11-24": ["glm": 10]])
        let merged = new.merged(over: new.merged(over: old))
        XCTAssertEqual(merged.days.count, 2)
        XCTAssertEqual(merged.tokens, ["2026-11-24": ["glm": 10]])
        XCTAssertEqual(old.merged(over: merged).tokens, merged.tokens)
    }

    func testTokenTilesCountOnlyDaysWithTokens() throws {
        let now = try XCTUnwrap(ISO8601DateFormatter.parseFlexible("2026-11-26T16:00:00Z"))
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(secondsFromGMT: 0)!
        let history = SpendHistory(currency: "USD", days: ["2026-11-22": ["glm": 9], "2026-11-24": ["glm": 1], "2026-11-25": ["qwen": 1]],
                                   tokens: ["2026-11-23": [:], "2026-11-24": ["glm": 3000], "2026-11-25": ["qwen": 1000]])
        let grid = ActivityGrid(days: [:], period: .week, today: now, calendar: calendar, spending: history.dailyTotals(.tokens))
        let tiles = Dictionary(uniqueKeysWithValues: history.periodTiles(for: grid, measure: .tokens))
        XCTAssertEqual(tiles["TOTAL TOKENS"], "4,000")
        XCTAssertEqual(tiles["TOP MODEL"], "glm")
        XCTAssertEqual(tiles["PEAK DAY"], "Nov 24")
        XCTAssertEqual(tiles["AVG / REPORTED DAY"], "1,333")
        XCTAssertEqual(tiles["REPORTED DAYS"], "3")
    }
}
