import SwiftUI

enum SpendingMode: String, CaseIterable {
    case tokens, models, money
    var title: String { rawValue.uppercased() }
    var measure: SpendHistory.Measure { self == .tokens ? .tokens : .money }

    /// The graphs this history can fill.
    static func available(for history: SpendHistory?) -> [Self] {
        allCases.filter {
            switch $0 {
            case .tokens: history?.hasTokens == true
            case .models: history?.hasModelBreakdown == true
            case .money: true
            }
        }
    }

    /// The user's choice while the history supports it, otherwise tokens before money.
    static func shown(_ chosen: Self?, for history: SpendHistory?) -> Self {
        let modes = available(for: history)
        if let chosen, modes.contains(chosen) { return chosen }
        return modes.contains(.tokens) ? .tokens : .money
    }
}

struct SpendingColumn: View {
    let service: Service
    let history: SpendHistory?
    let mode: SpendingMode
    let period: ActivityPeriod
    @State private var selected: DayKey?
    @State private var visibleWeeks: Int?

    private static let colors: [Color] = [
        .init(red: 0.39, green: 0.68, blue: 0.96), .orange, .mint,
        .init(red: 168.0 / 255, green: 174.0 / 255, blue: 184.0 / 255),
        .pink, .yellow, .cyan,
    ]

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let history, !history.days.isEmpty {
                let measure = mode.measure
                let amounts = history.amounts(measure)
                let totals = history.dailyTotals(measure)
                let grid = ActivityGrid(days: [:], period: period, visibleWeeks: visibleWeeks, spending: totals)
                SummaryTiles(items: history.periodTiles(for: grid, measure: measure))
                if period == .week {
                    week(grid.cells[0].compactMap { $0 }, history: history)
                    Text(selected.map { description($0, amounts: amounts[$0], history: history) } ?? " ")
                        .caption()
                        .lineLimit(2, reservesSpace: true)
                } else {
                    ActivityCalendar(grid: grid, accent: DashboardStyle.accent(for: service), chipText: { day in
                        totals[day.key].map { history.text($0, measure) } ?? "No data"
                    }, dayDetails: mode != .money ? { day in
                        breakdown(amounts[day.key], history: history)
                    } : nil) { width in
                        visibleWeeks = ActivityGrid.weeksFitting(width: width)
                    }
                }
                if history.estimated { Text("Estimated from balance changes").caption() }
            } else {
                Text("No spending history yet")
                    .caption()
            }
        }
        .onChange(of: period) { _, _ in selected = nil }
        .onChange(of: mode) { _, _ in selected = nil }
    }

    private func week(_ days: [ActivityGrid.Day], history: SpendHistory) -> some View {
        let byDay = history.amounts(mode.measure)
        let peak = max(days.map {
            let amounts = byDay[$0.key]
            return mode == .models ? (amounts ?? [:]).values.filter { $0 > 0 }.reduce(0, +) : sum(amounts)
        }.max() ?? 0, 0.000_001)
        let models = history.days.keys.sorted().flatMap { day in
            (history.days[day] ?? [:]).keys.filter { !$0.isEmpty }.sorted()
        }
        var seen: Set<String> = []
        let names = models.filter { seen.insert($0).inserted }
        let colors = Dictionary(uniqueKeysWithValues: names.enumerated().map { index, name in
            (name, Self.colors[index % Self.colors.count])
        })
        return HStack(alignment: .bottom, spacing: 4) {
            ForEach(Array(days.enumerated()), id: \.element.key) { index, day in
                let amounts = byDay[day.key]
                let items = mode == .models ? (amounts ?? [:]).filter { !$0.key.isEmpty }.sorted { $0.key < $1.key } : []
                VStack(spacing: 7) {
                    dayButton(day.key, amounts: amounts, history: history) {
                        ZStack(alignment: .bottom) {
                            VStack(spacing: 0) {
                                ForEach(0..<4) { i in
                                    Rectangle().fill(.white.opacity(0.07)).frame(height: 1)
                                    if i < 3 { Spacer(minLength: 0) }
                                }
                            }
                            if let amounts {
                                if items.isEmpty {
                                    Rectangle().fill(Self.colors[0]).frame(height: max(1, 96 * sum(amounts) / peak))
                                        .clipShape(RoundedRectangle(cornerRadius: 4))
                                } else {
                                    VStack(spacing: 0) {
                                        ForEach(items, id: \.key) { model, value in
                                            Rectangle().fill(colors[model] ?? Self.colors[0]).frame(height: max(0, 96 * value / peak))
                                        }
                                    }
                                    .clipShape(RoundedRectangle(cornerRadius: 4))
                                }
                            }
                        }
                        .frame(height: 96)
                        .padding(.horizontal, 5)
                    }
                    Text(index.isMultiple(of: 3) ? day.date.formatted(.dateTime.day().month(.abbreviated)) : " ")
                        .font(.app(9))
                        .lineLimit(1)
                        .foregroundStyle(DashboardStyle.caption)
                }
                .frame(maxWidth: .infinity)
            }
        }
    }

    private func dayButton<Content: View>(_ date: DayKey, amounts: [String: Double]?, history: SpendHistory,
                                         @ViewBuilder content: () -> Content) -> some View {
        Button { selected = date } label: { content().contentShape(Rectangle()) }
            .buttonStyle(.plain)
            .onHover { hovering in if hovering { selected = date } else if selected == date { selected = nil } }
            .accessibilityLabel(description(date, amounts: amounts, history: history))
            .help(description(date, amounts: amounts, history: history))
    }

    private func description(_ date: DayKey, amounts: [String: Double]?, history: SpendHistory) -> String {
        guard let amounts else { return "\(date) · No data" }
        let total = history.text(amounts.values.reduce(0, +), mode.measure)
        let details = mode != .money ? breakdown(amounts, history: history) : nil
        return [date, total, details].compactMap { $0 }.joined(separator: " · ")
    }

    private func breakdown(_ amounts: [String: Double]?, history: SpendHistory) -> String? {
        let details = (amounts ?? [:]).filter { !$0.key.isEmpty }.sorted { $0.value > $1.value }.map {
            "\($0.key) \(history.text($0.value, mode.measure))"
        }
        return details.isEmpty ? nil : details.joined(separator: " · ")
    }

    private func sum(_ amounts: [String: Double]?) -> Double { max(0, (amounts ?? [:]).values.reduce(0, +)) }

}
