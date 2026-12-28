import SwiftUI

/// Commits from lcommit-recap with the tokens spent on the same days and in the same
/// projects. It only puts them side by side: neither says who wrote the code.
struct GitSection: View {
    let store: LimitsStore
    let width: CGFloat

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
            // lcommit-recap sends 26 weeks; more columns would look like idle ones.
            visibleWeeks: visibleWeeks.map { min($0, ActivityGrid.maxWeeks) }
        )
        let report = GitReport(
            summary: summary, requested: store.git.requested, tokens: store.activity.directories,
            period: grid.cells.joined().compactMap { $0?.key },
            // One column stacks everything, and the dashboard cannot scroll.
            maxProjects: width >= Self.wideLayout ? 5 : 3
        )
        if width >= Self.wideLayout {
            HStack(alignment: .top, spacing: 2 * ExpandedView.columnPadding) {
                calendar(grid, summary: summary)
                VStack(alignment: .leading, spacing: 14) {
                    tiles(report)
                    projects(report)
                }
                .frame(maxWidth: .infinity, alignment: .topLeading)
            }
        } else {
            tiles(report)
            calendar(grid, summary: summary)
            projects(report)
        }
    }

    private func tiles(_ report: GitReport) -> some View {
        SummaryTiles(items: [
            ("COMMITS TODAY", TokenFormat.count(report.today.commits)),
            ("THIS WEEK", TokenFormat.count(report.thisWeek.commits)),
            ("STREAK", report.streak == 1 ? "1 day" : "\(report.streak) days"),
            ("COMMITS", TokenFormat.count(report.total.commits)),
            ("LINES ADDED", TokenFormat.count(report.total.added)),
            ("LINES DELETED", TokenFormat.count(report.total.deleted)),
        ])
    }

    private func calendar(_ grid: ActivityGrid, summary: GitSummary) -> some View {
        ActivityCalendar(grid: grid, accent: DashboardStyle.git, chipText: { day in
            Self.commits(day.tokens)
        }, dayDetails: { day in
            let lines = summary.days[day.key] ?? GitDay()
            let tokens = store.activity.tokensByDay[day.key] ?? 0
            return "+\(TokenFormat.count(lines.added)) −\(TokenFormat.count(lines.deleted)) LINES"
                + "\n\(TokenFormat.count(tokens)) TOKENS THE SAME DAY"
        }) { width in
            visibleWeeks = ActivityGrid.weeksFitting(width: width)
        }
        .frame(maxWidth: .infinity, alignment: .topLeading)
    }

    @ViewBuilder
    private func projects(_ report: GitReport) -> some View {
        if !report.projects.isEmpty || report.otherTokens > 0 {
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
                        .help("Tokens spent outside the repositories lcommit-recap knows")
                }
                Text((report.hiddenProjects > 0 ? "\(report.hiddenProjects) MORE NOT SHOWN · " : "")
                     + "TOKENS BY PROJECT COVER SESSION LOGS STILL ON THIS MAC")
                    .caption(size: 8.5)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .monospacedDigit()
        }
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
                store.git.openInTerminal()
            } label: {
                Text("OPEN LCOMMIT-RECAP")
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

    /// "950", "12.3K", "4.5M".
    static func short(_ value: Int) -> String {
        value.formatted(.number.locale(.english).notation(.compactName).precision(.fractionLength(0...1)))
    }
}
