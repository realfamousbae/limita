import SwiftUI

/// Commits from the `limita` command with the tokens spent on the same days and in the same
/// projects, for the chosen period or the day under the pointer. It only puts them side by side: neither says who wrote the code.
struct GitSection: View {
    let store: LimitsStore
    let width: CGFloat

    /// The day under the pointer. While there is one, every number is about it.
    @State var hoveredDay: DayKey?
    @State private var visibleWeeks: Int?

    /// From here the projects sit beside the calendar instead of under it.
    private static let wideLayout: CGFloat = 640

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let summary = store.git.summary {
                content(summary)
            } else {
                Text(store.git.problem?.text ?? "Reading your repositories…")
                    .font(.app(DashboardStyle.valueSize))
                    .foregroundStyle(DashboardStyle.caption)
                    .fixedSize(horizontal: false, vertical: true)
            }
            footer
        }
        .padding(.horizontal, ExpandedView.columnPadding)
        .padding(.top, 6)
        .padding(.bottom, 14)
        .frame(maxWidth: .infinity, alignment: .topLeading)
    }

    @ViewBuilder
    private func content(_ summary: GitSummary) -> some View {
        let grid = ActivityGrid(
            days: summary.days.mapValues { DayStats(tokens: $0.commits) }, period: store.activity.period,
            // `limita` sends 26 weeks; more columns would look like idle ones.
            visibleWeeks: visibleWeeks.map { min($0, ActivityGrid.maxWeeks) }
        )
        let shown = grid.cells.joined().compactMap { $0 }.sorted { $0.key < $1.key }
        let day = shown.first { $0.key == hoveredDay }
        let period = report(summary, days: shown)
        let report = day.map { self.report(summary, days: [$0]) } ?? period
        let title = day.map(ActivityCalendar.dateText) ?? Self.title(store.activity.period, from: shown.first?.date)
        let tiles = tiles(report, days: day.map { [$0] } ?? shown, dayOf: day == nil ? nil : period)

        if width >= Self.wideLayout {
            HStack(alignment: .top, spacing: 2 * ExpandedView.columnPadding) {
                calendar(grid)
                VStack(alignment: .leading, spacing: 14) {
                    heading(title)
                    tiles
                    projects(report, period: period)
                }
                .frame(maxWidth: .infinity, alignment: .topLeading)
            }
        } else {
            heading(title)
            tiles
            calendar(grid)
            projects(report, period: period)
        }
    }

    private func report(_ summary: GitSummary, days: [ActivityGrid.Day]) -> GitReport {
        GitReport(
            summary: summary, requested: store.git.requested, tokens: store.activity.directories,
            tokensByDay: store.activity.tokensByDay, period: days.map(\.key),
            // One column stacks everything, and the dashboard cannot scroll.
            maxProjects: width >= Self.wideLayout ? 5 : 3
        )
    }

    private func heading(_ title: String) -> some View {
        Text(title)
            .font(.app(DashboardStyle.meterCaptionSize))
            .tracking(DashboardStyle.captionTracking)
            .foregroundStyle(DashboardStyle.git)
            .lineLimit(1)
    }

    static func title(_ period: ActivityPeriod, from first: Date?) -> String {
        switch period {
        case .week: "LAST 7 DAYS"
        case .month: "LAST 5 WEEKS"
        case .all:
            first.map {
                "SINCE " + $0.formatted(.dateTime.locale(.english).month(.abbreviated).day()).uppercased()
            } ?? "ALL"
        }
    }

    /// `period` is the whole period's report when `report` is about one of its days.
    private func tiles(_ report: GitReport, days: [ActivityGrid.Day], dayOf period: GitReport?) -> some View {
        var items = [
            ("COMMITS", TokenFormat.count(report.total.commits)),
            ("LINES ADDED", TokenFormat.count(report.total.added)),
            ("LINES DELETED", TokenFormat.count(report.total.deleted)),
            ("TOKENS", TokenFormat.count(report.totalTokens)),
        ]
        if let period {
            items.append(("PROJECTS", TokenFormat.count(report.activeProjects)))
            items.append(("SHARE OF PERIOD", Self.share(report.total.commits, of: period.total.commits)))
        } else {
            items.append(("ACTIVE DAYS", "\(report.activeDays) of \(days.count)"))
            items.append(("BEST STREAK", report.bestStreak == 1 ? "1 day" : "\(report.bestStreak) days"))
        }
        return SummaryTiles(items: items)
    }

    private func calendar(_ grid: ActivityGrid) -> some View {
        ActivityCalendar(
            grid: grid, accent: DashboardStyle.git, chipText: { Self.commits($0.tokens) },
            onHover: { hoveredDay = $0?.key }
        ) { width in
            visibleWeeks = ActivityGrid.weeksFitting(width: width)
        }
        .frame(maxWidth: .infinity, alignment: .topLeading)
    }

    /// Always as tall as for the whole period: the window follows the content's height,
    /// and must not jump while the pointer moves over the days.
    @ViewBuilder
    private func projects(_ report: GitReport, period: GitReport) -> some View {
        let rows = Self.rowCount(period)
        if rows > 0 {
            VStack(alignment: .leading, spacing: 5) {
                row("PROJECT", "COMMITS", "LINES", "TOKENS")
                    .font(.app(DashboardStyle.captionSize))
                    .foregroundStyle(DashboardStyle.caption)
                ForEach(Array(report.projects.enumerated()), id: \.offset) { _, project in
                    row(
                        project.name, TokenFormat.count(project.total.commits),
                        Self.short(project.total.added + project.total.deleted), Self.short(project.tokens)
                    )
                    .font(.app(DashboardStyle.valueSize))
                    .help(project.name)
                }
                if report.otherTokens > 0 {
                    row("Other", "—", "—", Self.short(report.otherTokens))
                        .font(.app(DashboardStyle.valueSize))
                        .foregroundStyle(DashboardStyle.caption)
                        .help("Tokens spent outside the repositories limita knows")
                }
                if report.unattributedTokens > 0 {
                    row("No project data", "—", "—", Self.short(report.unattributedTokens))
                        .font(.app(DashboardStyle.valueSize))
                        .foregroundStyle(DashboardStyle.caption)
                        .help("The session logs of these days are gone, so only their totals are known")
                }
                ForEach(0..<max(0, rows - Self.rowCount(report)), id: \.self) { _ in
                    row(" ", " ", " ", " ")
                        .font(.app(DashboardStyle.valueSize))
                        .accessibilityHidden(true)
                }
                // A day's note is never longer than its period's.
                projectsNote(period)
                    .hidden()
                    .overlay(alignment: .topLeading) { projectsNote(report) }
            }
            .monospacedDigit()
        }
    }

    private static func rowCount(_ report: GitReport) -> Int {
        report.projects.count + (report.otherTokens > 0 ? 1 : 0) + (report.unattributedTokens > 0 ? 1 : 0)
    }

    private func projectsNote(_ report: GitReport) -> some View {
        Text(report.hiddenProjects > 0 ? "\(report.hiddenProjects) MORE NOT SHOWN" : " ")
            .caption(size: 8.5)
            .fixedSize(horizontal: false, vertical: true)
    }

    private func row(_ name: String, _ commits: String, _ lines: String, _ tokens: String) -> some View {
        HStack(spacing: 6) {
            Text(name).lineLimit(1).truncationMode(.middle)
                .frame(maxWidth: .infinity, alignment: .leading)
            Text(commits).lineLimit(1).frame(width: 52, alignment: .trailing)
            Text(lines).lineLimit(1).frame(width: 52, alignment: .trailing)
            Text(tokens).lineLimit(1).frame(width: 58, alignment: .trailing)
        }
    }

    private var footer: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(note).caption().lineLimit(3).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            Button {
                store.terminal.open()
            } label: {
                Text(store.terminal.title.uppercased())
                    .font(.app(DashboardStyle.captionSize))
                    .tracking(DashboardStyle.captionTracking)
                    .foregroundStyle(DashboardStyle.caption)
                    .fixedSize()
                    .padding(.horizontal, 10)
                    .frame(height: 22)
                    .background(Capsule().fill(Color.white.opacity(0.08)))
                    .contentShape(Capsule())
            }
            .buttonStyle(DashboardButtonStyle())
            .disabled(store.git.problem == .notInstalled)
            .onAppear { store.terminal.reload() }
        }
    }

    private var note: String {
        guard let summary = store.git.summary else { return "" }
        let time = summary.generatedAt.formatted(.dateTime.locale(.english).month(.abbreviated).day().hour().minute())
        if let problem = store.git.problem { return "AS OF \(time.uppercased()) · \(problem.text)" }
        return summary.partial ? "SOME FOLDERS OR HISTORY COULD NOT BE READ" : ""
    }

    static func commits(_ count: Int) -> String {
        count == 1 ? "1 commit" : "\(TokenFormat.count(count)) commits"
    }

    static func share(_ part: Int, of whole: Int) -> String {
        guard whole > 0 else { return "—" }
        let percent = 100 * Double(part) / Double(whole)
        return part > 0 && percent < 1 ? "<1%" : "\(Int(percent.rounded()))%"
    }

    /// "950", "12.3K", "4.5M".
    static func short(_ value: Int) -> String {
        value.formatted(.number.locale(.english).notation(.compactName).precision(.fractionLength(0...1)))
    }
}
