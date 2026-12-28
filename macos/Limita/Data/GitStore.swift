import AppKit
import Observation

/// Commits from the `limita` command. Nothing runs until the user connects Git in Settings, and
/// nothing is written to disk.
@Observable
@MainActor
final class GitStore {
    static let maxAge: TimeInterval = 5 * 60

    private(set) var isConnected: Bool
    private(set) var isRefreshing = false
    /// The last good answer; kept, with its time, while a newer one cannot be had.
    private(set) var summary: GitSummary?
    /// The folders `summary` was asked about, in order.
    private(set) var requested: [String] = []
    private(set) var problem: GitProblem?

    @ObservationIgnored private let settings: ServiceSettings
    @ObservationIgnored private let client: GitRecapClient
    @ObservationIgnored private var lastAttempt: Date?
    @ObservationIgnored private var asked: Set<String> = []
    /// Changes on every connect and disconnect, so a late answer is dropped.
    @ObservationIgnored private var generation = 0

    init(settings: ServiceSettings = ServiceSettings(), client: GitRecapClient = GitRecapClient()) {
        self.settings = settings
        self.client = client
        isConnected = settings.gitConnected
    }

    func connect(directories: [String]) {
        setConnected(true)
        refresh(directories: directories, force: true)
    }

    func disconnect() {
        setConnected(false)
    }

    private func setConnected(_ connected: Bool) {
        generation += 1
        isConnected = connected
        settings.gitConnected = connected
        isRefreshing = false
        summary = nil
        requested = []
        problem = nil
        lastAttempt = nil
        asked = []
    }

    /// Asks again when forced, after `maxAge`, or when there are folders not asked about.
    func refresh(directories: [String], force: Bool = false, now: Date = Date()) {
        guard isConnected, !isRefreshing else { return }
        let isRecent = lastAttempt.map { now.timeIntervalSince($0) < Self.maxAge } ?? false
        guard force || !isRecent || !asked.isSuperset(of: directories) else { return }

        isRefreshing = true
        lastAttempt = now
        asked = Set(directories)
        let current = generation
        let client = client
        let directories = directories.sorted()
        Task {
            let result = await Task.detached(priority: .utility) {
                Result { try client.fetch(directories: directories) }
            }.value
            guard current == generation else { return }
            isRefreshing = false
            switch result {
            case .success(let answer):
                summary = answer
                requested = directories
                problem = nil
            case .failure(let error):
                problem = error as? GitProblem ?? .failed
            }
        }
    }

    /// Opens `limita` in the app that runs command-line tools, Terminal by default.
    func openInTerminal() {
        guard let executable = client.findExecutable() else { return }
        NSWorkspace.shared.open(executable)
    }
}
