import Foundation

/// One day of commits.
struct GitDay: Decodable, Equatable, Sendable {
    var commits = 0
    var added = 0
    var deleted = 0

    static func + (a: GitDay, b: GitDay) -> GitDay {
        GitDay(commits: a.commits + b.commits, added: a.added + b.added, deleted: a.deleted + b.deleted)
    }
}

/// What `lcommit-recap export --json` answers: numbers and short project names. Limita
/// keeps it in memory only.
struct GitSummary: Decodable, Equatable, Sendable {
    static let supportedVersion = 1

    struct Project: Decodable, Equatable, Sendable {
        /// Valid within this answer only.
        let id: Int
        let name: String
        let days: [DayKey: GitDay]
    }

    let version: Int
    let generatedAt: Date
    /// Some folders or histories could not be read in full.
    let partial: Bool
    let days: [DayKey: GitDay]
    let projects: [Project]
    /// The project of each folder asked about, in the same order.
    let directories: [Int?]
}

/// The Git view's numbers for the days a period shows.
struct GitReport: Equatable {
    struct Row: Equatable {
        let name: String
        let total: GitDay
        let tokens: Int
    }

    let today: GitDay
    let thisWeek: GitDay
    /// Days in a row with commits, up to today, or yesterday if today has none yet.
    let streak: Int
    let total: GitDay
    /// Most commits first, then most tokens.
    let projects: [Row]
    let hiddenProjects: Int
    /// Tokens spent in folders that belong to no project lcommit-recap knows.
    let otherTokens: Int

    /// `requested` is the list of folders the summary was asked about.
    init(
        summary: GitSummary, requested: [String], tokens: ActivityReader.DirectoryTokens, period keys: [DayKey],
        maxProjects: Int = 5, now: Date = Date(), calendar: Calendar = .activity
    ) {
        let formatter = DayKeys.formatter(timeZone: calendar.timeZone)
        let midnight = calendar.startOfDay(for: now)
        func day(_ daysAgo: Int) -> GitDay {
            let date = calendar.date(byAdding: .day, value: -daysAgo, to: midnight)!
            return summary.days[formatter.string(from: date)] ?? GitDay()
        }

        today = day(0)
        let weekday = (calendar.component(.weekday, from: midnight) + 5) % 7 // Monday = 0
        thisWeek = (0...weekday).map(day).reduce(GitDay(), +)
        let first = today.commits > 0 ? 0 : 1
        var length = 0
        while day(first + length).commits > 0 { length += 1 }
        streak = length

        func sum(_ days: [DayKey: GitDay]) -> GitDay {
            keys.compactMap { days[$0] }.reduce(GitDay(), +)
        }
        total = sum(summary.days)

        let owners = Dictionary(zip(requested, summary.directories), uniquingKeysWith: { first, _ in first })
        var spent: [Int: Int] = [:]
        var other = 0
        for (directory, days) in tokens {
            let count = keys.reduce(0) { $0 + (days[$1] ?? 0) }
            if let owner = owners[directory] ?? nil {
                spent[owner, default: 0] += count
            } else {
                other += count
            }
        }
        otherTokens = other

        let rows = summary.projects
            .map { Row(name: $0.name, total: sum($0.days), tokens: spent[$0.id] ?? 0) }
            .filter { $0.total.commits > 0 || $0.tokens > 0 }
            .sorted {
                ($0.total.commits, $0.tokens, $1.name) > ($1.total.commits, $1.tokens, $0.name)
            }
        projects = Array(rows.prefix(maxProjects))
        hiddenProjects = rows.count - projects.count
    }
}
