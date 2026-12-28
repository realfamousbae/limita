import Foundation
import Observation

/// The activity panel under the dashboard: whether it is open, which period it shows,
/// and each service's graph. Logs are scanned while the panel is open, and otherwise once
/// an hour: Claude Code deletes old ones, and a day nobody looked at would be lost.
@Observable
@MainActor
final class ActivityStore {
    /// How old the saved history may get while the panel is closed.
    static let historyInterval: TimeInterval = 60 * 60
    static let expandedKey = "activityExpanded"
    static let periodKey = "activityPeriod"
    static let showsGitKey = "activityShowsGit"

    /// Saved, so the dashboard opens the way the user left it.
    var isExpanded: Bool {
        didSet {
            guard isExpanded != oldValue else { return }
            defaults.set(isExpanded, forKey: Self.expandedKey)
        }
    }
    /// Saved like `isExpanded`.
    var period: ActivityPeriod {
        didSet {
            guard period != oldValue else { return }
            defaults.set(period.rawValue, forKey: Self.periodKey)
            rebuild()
        }
    }
    /// The Git view instead of the token graphs, once Git is connected. Saved too.
    var showsGit: Bool {
        didSet { if showsGit != oldValue { defaults.set(showsGit, forKey: Self.showsGitKey) } }
    }
    /// Tokens of all scanned services: per day, and per working folder and day.
    private(set) var tokensByDay: [DayKey: Int] = [:]
    private(set) var directories: ActivityReader.DirectoryTokens = [:]
    @ObservationIgnored var onScanned: (() -> Void)?
    /// Built when the data or the period change, not on every render: hovering
    /// re-renders the graph many times a second.
    private(set) var grids: [Service: ActivityGrid] = [:]
    /// No scan has finished yet, so there is nothing to show.
    var isLoaded: Bool { lastScan != nil }

    @ObservationIgnored private var days: [Service: [DayKey: DayStats]] = [:]
    @ObservationIgnored private let reader: ActivityReader
    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private var lastScan: Date?
    @ObservationIgnored private var lastKept: Date?
    @ObservationIgnored private var isScanning = false
    /// What the panel asked for while the history was being kept.
    @ObservationIgnored private var waiting: [Service]?
    @ObservationIgnored private var widths: [Service: Int] = [:]

    func setGraphWidth(_ width: CGFloat, for service: Service) {
        let weeks = ActivityGrid.weeksFitting(width: width)
        guard widths[service] != weeks else { return }
        widths[service] = weeks
        if period == .all, let serviceDays = days[service] {
            grids[service] = ActivityGrid(days: serviceDays, period: period, visibleWeeks: weeks)
        }
    }

    init(reader: ActivityReader = ActivityReader(), defaults: UserDefaults = ServiceSettings.standardDefaults) {
        self.reader = reader
        self.defaults = defaults
        isExpanded = defaults.bool(forKey: Self.expandedKey)
        showsGit = defaults.bool(forKey: Self.showsGitKey)
        period = defaults.string(forKey: Self.periodKey).flatMap(ActivityPeriod.init(rawValue:)) ?? .all
    }

    /// Rescans unless that happened within `maxAge`. Unchanged files are not re-read, so
    /// a rescan is cheap after the first.
    func refresh(_ services: [Service], ifOlderThan maxAge: TimeInterval = 0) {
        guard isExpanded else { return }
        scan(services, ifOlderThan: maxAge)
    }

    /// Saves the days to the history even if the panel is never opened. Reads only what is
    /// new, so nothing is shown from it: the panel also needs the tokens by folder.
    func keepHistory(_ services: [Service]) {
        guard !isScanning, !services.isEmpty else { return }
        let last = [lastScan, lastKept].compactMap { $0 }.max()
        if let last, Date().timeIntervalSince(last) < Self.historyInterval { return }
        isScanning = true
        let reader = reader
        Task {
            await Task.detached(priority: .utility) { _ = reader.scan(services, recentOnly: true) }.value
            lastKept = Date()
            isScanning = false
            // The panel was opened meanwhile.
            if let services = waiting { refresh(services) }
        }
    }

    private func scan(_ services: [Service], ifOlderThan maxAge: TimeInterval) {
        guard !services.isEmpty else { return }
        if let lastScan, Date().timeIntervalSince(lastScan) < maxAge { return }
        guard !isScanning else { waiting = services; return }
        waiting = nil
        isScanning = true
        let reader = reader
        Task {
            let result = await Task.detached(priority: .utility) { reader.scan(services) }.value
            days.merge(result.days) { _, new in new }
            tokensByDay = result.days.values.reduce(into: [:]) { sum, days in
                sum.merge(days.mapValues(\.tokens), uniquingKeysWith: +)
            }
            directories = result.directories
            lastScan = Date()
            isScanning = false
            waiting = nil
            rebuild()
            onScanned?()
        }
    }

    private func rebuild() {
        let period = period
        grids = Dictionary(uniqueKeysWithValues: days.map { service, serviceDays in
            (service, ActivityGrid(days: serviceDays, period: period, visibleWeeks: widths[service]))
        })
    }
}
