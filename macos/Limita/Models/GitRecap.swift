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

/// What `limita export --json` answers: numbers and short project names. Limita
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

/// The Git view's numbers for a period, or for one day of it.
struct GitReport: Equatable {
    struct Row: Equatable {
        let name: String
        let total: GitDay
        let tokens: Int
    }

    let total: GitDay
    /// Most commits first, then most tokens.
    let projects: [Row]
    let hiddenProjects: Int
    /// Tokens spent in folders that belong to no project `limita` knows.
    let otherTokens: Int
    /// Tokens of days whose session logs are gone: only their total was saved.
    let unattributedTokens: Int
    /// All tokens of the period; the rows above add up to it.
    let totalTokens: Int

    /// Days with commits.
    let activeDays: Int
    /// The longest run of days with commits.
    let bestStreak: Int
    /// Projects with commits.
    let activeProjects: Int

    /// `requested` is the list of folders the summary was asked about; `keys` are the days
    /// to count, without gaps.
    init(
        summary: GitSummary, requested: [String], tokens: ActivityReader.DirectoryTokens,
        tokensByDay: [DayKey: Int], period keys: [DayKey],
        maxProjects: Int = 5
    ) {
        var active = 0, run = 0, best = 0
        for key in keys.sorted() {
            if (summary.days[key]?.commits ?? 0) > 0 {
                active += 1
                run += 1
                best = max(best, run)
            } else {
                run = 0
            }
        }
        activeDays = active
        bestStreak = best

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
        let attributed = spent.values.reduce(other, +)
        totalTokens = max(attributed, keys.reduce(0) { $0 + (tokensByDay[$1] ?? 0) })
        unattributedTokens = totalTokens - attributed

        let rows = summary.projects
            .map { Row(name: $0.name, total: sum($0.days), tokens: spent[$0.id] ?? 0) }
            .filter { $0.total.commits > 0 || $0.tokens > 0 }
            .sorted {
                ($0.total.commits, $0.tokens, $1.name) > ($1.total.commits, $1.tokens, $0.name)
            }
        activeProjects = rows.filter { $0.total.commits > 0 }.count
        projects = Array(rows.prefix(maxProjects))
        hiddenProjects = rows.count - projects.count
    }
}
