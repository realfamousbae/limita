import Foundation

/// Why there are no fresh commits to show.
enum GitProblem: Error, Equatable {
    case notInstalled
    /// Installed, but without `export`.
    case outdated
    /// Speaks a newer format than this Limita.
    case unsupported
    /// No folders chosen in lcommit-recap yet.
    case notConfigured
    /// Its storage is locked, usually because it is open in a terminal.
    case busy
    case timedOut
    case failed

    var text: String {
        switch self {
        case .notInstalled: "lcommit-recap is not installed."
        case .outdated: "Update lcommit-recap: this version cannot share its numbers."
        case .unsupported: "Update Limita to read this version of lcommit-recap."
        case .notConfigured: "Open lcommit-recap in a terminal and choose your project folders."
        case .busy: "lcommit-recap is open or its storage is locked. Close it, then refresh."
        case .timedOut: "lcommit-recap did not answer in time. Refresh to try again."
        case .failed: "lcommit-recap could not read your Git history."
        }
    }
}

/// Runs `lcommit-recap export --json`. The folders go through stdin, so they do not show
/// up in the process list, and the answer names projects without their paths.
///
/// Set `LIMITA_LCOMMIT_CLI` to another executable (see `scripts/fake-lcommit`) to test.
struct GitRecapClient: Sendable {
    static let releases = URL(string: "https://github.com/realfamousbae/lcommit-recap/releases/latest")!

    var timeout: TimeInterval = 60
    /// Injectable so tests never start the real CLI.
    var findExecutable: @Sendable () -> URL? = {
        if let path = ProcessInfo.processInfo.environment["LIMITA_LCOMMIT_CLI"] { return URL(fileURLWithPath: path) }
        // Fake numbers must not mix with the user's own projects.
        if ProviderClient.isDemo { return nil }
        return CLILocator.find("lcommit-recap", alsoIn: ["\(NSHomeDirectory())/.cargo/bin"])
    }

    /// Blocks until the CLI answers; call it off the main thread.
    func fetch(directories: [String]) throws -> GitSummary {
        guard let executable = findExecutable() else { throw GitProblem.notInstalled }
        let request = try JSONEncoder().encode(["directories": directories])

        let process = Process()
        process.executableURL = executable
        process.arguments = ["export", "--json"]
        process.environment = CLILocator.environment
        let stdin = Pipe()
        let stdout = Pipe()
        process.standardInput = stdin
        process.standardOutput = stdout
        process.standardError = FileHandle.nullDevice

        do { try process.run() } catch { throw GitProblem.failed }
        let deadline = Deadline(process, after: timeout)
        // An old version exits without reading its input.
        signal(SIGPIPE, SIG_IGN)
        try? stdin.fileHandleForWriting.write(contentsOf: request)
        try? stdin.fileHandleForWriting.close()
        let output = (try? stdout.fileHandleForReading.readToEnd()) ?? Data()
        process.waitUntilExit()
        if deadline.cancel() { throw GitProblem.timedOut }

        guard process.terminationReason == .exit else { throw GitProblem.failed }
        switch process.terminationStatus {
        case 0: return try Self.summary(from: output, asked: directories.count)
        case 2: throw GitProblem.outdated
        case 3: throw GitProblem.notConfigured
        case 4: throw GitProblem.busy
        default: throw GitProblem.failed
        }
    }

    static func summary(from data: Data, asked: Int) throws -> GitSummary {
        struct Version: Decodable { let version: Int }
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        guard let version = try? decoder.decode(Version.self, from: data).version else { throw GitProblem.failed }
        guard version == GitSummary.supportedVersion else { throw GitProblem.unsupported }
        guard let summary = try? decoder.decode(GitSummary.self, from: data),
              summary.directories.count == asked else { throw GitProblem.failed }
        return summary
    }

    /// Kills the process when its time is up.
    private final class Deadline: @unchecked Sendable {
        private let lock = NSLock()
        private var expired = false
        private var cancelled = false

        init(_ process: Process, after timeout: TimeInterval) {
            DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + timeout) { [self] in
                lock.lock()
                defer { lock.unlock() }
                guard !cancelled, process.isRunning else { return }
                expired = true
                kill(process.processIdentifier, SIGKILL)
            }
        }

        /// Whether it had already fired.
        func cancel() -> Bool {
            lock.lock()
            defer { lock.unlock() }
            cancelled = true
            return expired
        }
    }
}
