import CZstd
import Foundation

/// What one service did on one local day. Stored in `activity.json`; the same format
/// on Windows.
struct DayStats: Codable, Equatable, Sendable {
    /// Everything the model processed: the four kinds below added up.
    var tokens = 0
    /// Input not served from the cache.
    var input = 0
    var output = 0
    var cacheWrite = 0
    var cacheRead = 0
    /// Your prompts plus the model's replies.
    var messages = 0
    /// Tokens by model id.
    var models: [String: Int] = [:]
    /// Messages by local hour, 0...23.
    var hours: [Int] = Array(repeating: 0, count: 24)
    /// How a Codex day was counted: `codexCounting`, or nil up to 0.30.
    var counting: Int?

    /// Up to 0.30, a forked Codex session brought its parent's whole total along.
    static let codexCounting = 1

    init() {}

    init(tokens: Int) {
        self.tokens = tokens
    }

    var isActive: Bool { tokens > 0 || messages > 0 }

    /// Days saved by 0.8.0 are a bare token count.
    init(from decoder: Decoder) throws {
        if let tokens = try? decoder.singleValueContainer().decode(Int.self) {
            self.init(tokens: tokens)
            return
        }
        self.init()
        let container = try decoder.container(keyedBy: CodingKeys.self)
        tokens = try container.decodeIfPresent(Int.self, forKey: .tokens) ?? 0
        input = try container.decodeIfPresent(Int.self, forKey: .input) ?? 0
        output = try container.decodeIfPresent(Int.self, forKey: .output) ?? 0
        cacheWrite = try container.decodeIfPresent(Int.self, forKey: .cacheWrite) ?? 0
        cacheRead = try container.decodeIfPresent(Int.self, forKey: .cacheRead) ?? 0
        messages = try container.decodeIfPresent(Int.self, forKey: .messages) ?? 0
        models = try container.decodeIfPresent([String: Int].self, forKey: .models) ?? [:]
        let hours = try container.decodeIfPresent([Int].self, forKey: .hours) ?? []
        if hours.count == 24 { self.hours = hours }
        counting = try container.decodeIfPresent(Int.self, forKey: .counting)
    }

    /// Saved days are only ever raised: each count keeps the larger value.
    func merged(with other: DayStats) -> DayStats {
        var result = DayStats()
        result.tokens = max(tokens, other.tokens)
        result.input = max(input, other.input)
        result.output = max(output, other.output)
        result.cacheWrite = max(cacheWrite, other.cacheWrite)
        result.cacheRead = max(cacheRead, other.cacheRead)
        result.messages = max(messages, other.messages)
        result.models = models.merging(other.models, uniquingKeysWith: max)
        result.hours = zip(hours, other.hours).map { max($0, $1) }
        result.counting = [counting, other.counting].compactMap { $0 }.max()
        return result
    }

    /// Takes back what `naive` counted too much. Whatever else the day holds, such as
    /// sessions deleted since, stays. Nothing here may be less than in `naive`.
    func recounted(naive: DayStats, right: DayStats) -> DayStats {
        var result = self
        for count in [\DayStats.tokens, \.input, \.output, \.cacheWrite, \.cacheRead, \.messages] {
            result[keyPath: count] = max(0, self[keyPath: count] + right[keyPath: count] - naive[keyPath: count])
        }
        for model in Set(models.keys).union(right.models.keys) {
            let tokens = (models[model] ?? 0) + (right.models[model] ?? 0) - (naive.models[model] ?? 0)
            result.models[model] = tokens > 0 ? tokens : nil
        }
        result.hours = hours.indices.map { max(0, hours[$0] + right.hours[$0] - naive.hours[$0]) }
        return result
    }

    /// Adds another session's day.
    mutating func add(_ other: DayStats) {
        tokens += other.tokens
        input += other.input
        output += other.output
        cacheWrite += other.cacheWrite
        cacheRead += other.cacheRead
        messages += other.messages
        models.merge(other.models, uniquingKeysWith: +)
        hours = zip(hours, other.hours).map(+)
    }

    mutating func add(_ event: ActivityEvent) {
        tokens += event.tokens
        input += event.usage.input
        output += event.usage.output
        cacheWrite += event.usage.cacheWrite
        cacheRead += event.usage.cacheRead
        if event.isMessage {
            messages += 1
            hours[event.hour] += 1
        }
        if let model = event.model, event.tokens > 0 { models[model, default: 0] += event.tokens }
    }
}

/// Tokens by kind.
struct TokenUsage: Equatable, Sendable {
    var input = 0
    var output = 0
    var cacheWrite = 0
    var cacheRead = 0

    var total: Int { input + output + cacheWrite + cacheRead }

    func minus(_ other: TokenUsage) -> TokenUsage {
        TokenUsage(
            input: max(0, input - other.input),
            output: max(0, output - other.output),
            cacheWrite: max(0, cacheWrite - other.cacheWrite),
            cacheRead: max(0, cacheRead - other.cacheRead)
        )
    }
}

/// One counted thing in a log: a request's tokens, a message, or both.
struct ActivityEvent: Equatable, Sendable {
    let day: DayKey
    let hour: Int
    var model: String?
    var usage = TokenUsage()
    var isMessage = false
    /// The session's working folder. Kept in memory only, never in `activity.json`.
    var directory: String?

    var tokens: Int { usage.total }
}

/// Activity per local day for each service, read from the CLIs' own session logs.
///
/// - Claude Code: every assistant line in `~/.claude/projects/**/*.jsonl` carries the
///   request's `usage` and model; user lines are your prompts. Resumed and forked
///   sessions copy earlier lines into new files, so a request is counted once by
///   `message.id` + `requestId` and a prompt once by its `uuid`, whatever file it is in.
/// - Codex: a `token_usage_record` in `~/.codex/sessions/**/rollout-*.jsonl[.zst]`
///   carries one response's usage. Logs from before those records only have the session's
///   running total in `token_count` events; there a day gets the growth of that total. A
///   forked session starts from its parent's total, and its log can begin with a copy of
///   the parent's: neither counts again. Codex includes cached reads and writes in input.
///   Messages use legacy events or completed items, and the model comes from the record or
///   from `turn_context`.
///
/// Claude Code deletes old transcripts (30 days by default), so the days are kept in
/// `activity.json` and only ever raised, never lowered because their files are gone.
final class ActivityReader: @unchecked Sendable {
    typealias Days = [DayKey: DayStats]
    /// Tokens per working folder and day, from the logs that still exist.
    typealias DirectoryTokens = [String: [DayKey: Int]]

    struct Scan: Sendable {
        var days: [Service: Days] = [:]
        var directories: DirectoryTokens = [:]
    }

    /// What one session's log holds, or all of them together.
    struct CodexFile {
        var days: Days = [:]
        var directories: DirectoryTokens = [:]
        /// The same log counted like up to 0.30, to find out by how much a saved day is off.
        var naive: Days?
    }

    private let claudeProjects: URL
    private let codexDirectories: [URL]
    private let historyURL: URL
    private let lock = NSLock()
    /// Parsed files, so a scan only reads what changed since the last one.
    private var claudeFiles: [String: CachedFile<[String: ActivityEvent]>] = [:]
    private var codexFiles: [String: CachedFile<CodexFile>] = [:]

    init(
        home: URL = FileManager.default.homeDirectoryForCurrentUser,
        historyURL: URL = ActivityReader.defaultHistoryURL
    ) {
        claudeProjects = home.appendingPathComponent(".claude/projects", isDirectory: true)
        let codex = home.appendingPathComponent(".codex", isDirectory: true)
        codexDirectories = [
            codex.appendingPathComponent("sessions", isDirectory: true),
            codex.appendingPathComponent("archived_sessions", isDirectory: true),
        ]
        self.historyURL = historyURL
    }

    static var defaultHistoryURL: URL {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Limita", isDirectory: true)
            .appendingPathComponent("activity.json")
    }

    /// Scans the logs of `services`, merges them into the saved history and returns it.
    /// Slow on first run (every log is parsed); call it off the main thread.
    func read(_ services: [Service], timeZone: TimeZone = .current) -> [Service: Days] {
        scan(services, timeZone: timeZone).days
    }

    /// `read`, and where the tokens were spent.
    ///
    /// With `recentOnly` the history is brought up to date from far fewer logs: a service's
    /// days before its last saved one are complete, so only what changed since that day
    /// began is read. The folders are then incomplete.
    func scan(_ services: [Service], timeZone: TimeZone = .current, recentOnly: Bool = false) -> Scan {
        lock.lock()
        defer { lock.unlock() }
        let clock = LocalClock(timeZone: timeZone)
        let loaded = loadHistory()
        var history = loaded ?? [:]
        var directories: DirectoryTokens = [:]
        for service in services {
            var saved = history[service.rawValue] ?? [:]
            let lastDay = recentOnly ? saved.keys.max().flatMap(clock.formatter.date) : nil
            switch service {
            case .claude:
                saved = Self.merge(saved, scanClaude(clock, since: lastDay, directories: &directories))
            case .codex:
                let recount = Self.needsRecount(saved)
                let scanned = scanCodex(clock, recount: recount, since: recount ? nil : lastDay, directories: &directories)
                saved = Self.merge(saved, codex: scanned)
            // No local logs: DeepSeek is called by whatever tool holds the key.
            default: continue
            }
            history[service.rawValue] = saved
        }
        // A file that exists but cannot be read may still hold days whose logs are gone.
        if loaded != nil { saveHistory(history) }
        let days = Dictionary(uniqueKeysWithValues: services.map { ($0, history[$0.rawValue] ?? [:]) })
        return Scan(days: days, directories: directories)
    }

    static func merge(_ saved: Days, _ scanned: Days) -> Days {
        saved.merging(scanned) { $0.merged(with: $1) }
    }

    /// Some days were saved by a version that counted forked sessions twice.
    static func needsRecount(_ saved: Days) -> Bool {
        saved.values.contains { ($0.counting ?? 0) < DayStats.codexCounting }
    }

    static func merge(_ saved: Days, codex scanned: CodexFile) -> Days {
        var result = saved
        for (key, day) in saved where (day.counting ?? 0) < DayStats.codexCounting {
            var right = day
            if let naive = scanned.naive?[key] {
                // First what that version would save today. Its own predecessors, in turn,
                // took cache writes for input.
                var before = day.merged(with: naive)
                if naive.tokens >= day.tokens && naive.cacheWrite > day.cacheWrite {
                    before.input = naive.input
                    before.output = naive.output
                    before.cacheRead = naive.cacheRead
                    before.cacheWrite = naive.cacheWrite
                }
                right = before.recounted(naive: naive, right: scanned.days[key] ?? DayStats())
            }
            right.counting = DayStats.codexCounting
            // Nothing is left of a day that held nothing but a copy.
            result[key] = right.isActive ? right : nil
        }
        return merge(result, scanned.days.mapValues { day in
            var day = day
            day.counting = DayStats.codexCounting
            return day
        })
    }

    // MARK: - History file

    /// `nil` when there is a file but it cannot be read.
    private func loadHistory() -> [String: Days]? {
        do {
            return try JSONDecoder().decode([String: Days].self, from: Data(contentsOf: historyURL))
        } catch let error as CocoaError where error.code == .fileReadNoSuchFile {
            return [:]
        } catch {
            return nil
        }
    }

    private func saveHistory(_ history: [String: Days]) {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        guard let data = try? encoder.encode(history) else { return }
        try? FileManager.default.createDirectory(at: historyURL.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? data.write(to: historyURL, options: .atomic)
    }

    // MARK: - Claude Code

    private func scanClaude(_ clock: LocalClock, since: Date?, directories: inout DirectoryTokens) -> Days {
        let files = Self.logFiles(in: claudeProjects, since: since) { $0.pathExtension == "jsonl" }
        claudeFiles = Self.refresh(claudeFiles, files: files, isComplete: since == nil) { Self.claudeEvents(in: $0, clock: clock) }
        var events: [String: ActivityEvent] = [:]
        for file in claudeFiles.values {
            events.merge(file.value) { first, _ in first }
        }
        var days: Days = [:]
        for event in events.values {
            days[event.day, default: DayStats()].add(event)
            if let directory = event.directory, event.tokens > 0 {
                directories[directory, default: [:]][event.day, default: 0] += event.tokens
            }
        }
        return days
    }

    /// Events in one transcript: requests by `message.id` + `requestId`, prompts by `uuid`.
    static func claudeEvents(in log: LogContent, clock: LocalClock) -> [String: ActivityEvent]? {
        var events: [String: ActivityEvent] = [:]
        // Lines in a row share the folder, so they share one string too.
        var directory: String?
        let isWhole = forEachLine(in: log, containing: #""type":"#) { object in
            guard let type = object["type"] as? String, type == "assistant" || type == "user",
                  let message = object["message"] as? [String: Any],
                  let timestamp = object["timestamp"] as? String,
                  let date = ISO8601DateFormatter.parseFlexible(timestamp)
            else { return }
            let (day, hour) = clock.dayAndHour(date)

            if type == "assistant" {
                guard let usage = message["usage"] as? [String: Any] else { return }
                func count(_ key: String) -> Int { (usage[key] as? NSNumber)?.intValue ?? 0 }
                let tokens = TokenUsage(
                    input: count("input_tokens"),
                    output: count("output_tokens"),
                    cacheWrite: count("cache_creation_input_tokens"),
                    cacheRead: count("cache_read_input_tokens")
                )
                if let folder = object["cwd"] as? String, folder != directory { directory = folder }
                let model = (message["model"] as? String).flatMap { $0.hasPrefix("<") ? nil : $0 }
                let id = "a|\(message["id"] as? String ?? "")|\(object["requestId"] as? String ?? object["uuid"] as? String ?? "")"
                events[id] = ActivityEvent(day: day, hour: hour, model: model, usage: tokens, isMessage: true, directory: directory)
            } else if isPrompt(object, message: message), let uuid = object["uuid"] as? String {
                events["u|\(uuid)"] = ActivityEvent(day: day, hour: hour, isMessage: true)
            }
        }
        return isWhole ? events : nil
    }

    /// A line you typed: not a tool result, not a subagent's prompt, not command output.
    private static func isPrompt(_ object: [String: Any], message: [String: Any]) -> Bool {
        if object["isMeta"] as? Bool == true || object["isSidechain"] as? Bool == true { return false }
        if let text = message["content"] as? String {
            return !text.hasPrefix("<local-command-")
        }
        if let parts = message["content"] as? [[String: Any]] {
            return parts.contains { $0["type"] as? String == "text" }
                && !parts.contains { $0["type"] as? String == "tool_result" }
        }
        return false
    }

    // MARK: - Codex

    private func scanCodex(
        _ clock: LocalClock, recount: Bool, since: Date?, directories: inout DirectoryTokens
    ) -> CodexFile {
        var files = codexDirectories.flatMap { directory in
            Self.logFiles(in: directory, since: since) { url in
                let name = url.lastPathComponent
                return name.hasPrefix("rollout-") && (name.hasSuffix(".jsonl") || name.hasSuffix(".jsonl.zst"))
            }
        }
        // Codex swaps the plain log for the compressed one; for a moment there are both.
        let plain = Set(files.map(\.url.path).filter { !$0.hasSuffix(".zst") })
        files.removeAll { $0.url.pathExtension == "zst" && plain.contains($0.url.deletingPathExtension().path) }

        if recount { codexFiles = codexFiles.filter { $0.value.value.naive != nil } }
        codexFiles = Self.refresh(codexFiles, files: files, isComplete: since == nil) {
            Self.codexFile(in: $0, clock: clock, naive: recount)
        }
        var all = CodexFile(naive: recount ? [:] : nil)
        for file in codexFiles.values.map(\.value) {
            for (directory, tokens) in file.directories {
                directories[directory, default: [:]].merge(tokens, uniquingKeysWith: +)
            }
            for (key, day) in file.days { all.days[key, default: DayStats()].add(day) }
            for (key, day) in file.naive ?? [:] { all.naive?[key, default: DayStats()].add(day) }
        }
        return all
    }

    static func codexDays(in data: Data, clock: LocalClock) -> Days {
        codexFile(in: .plain(data), clock: clock)?.days ?? [:]
    }

    /// `nil` if a compressed log is damaged.
    static func codexFile(in log: LogContent, clock: LocalClock, naive: Bool = false) -> CodexFile? {
        var counter = CodexCounter(clock: clock)
        var old = naive ? CodexCounter(clock: clock, naive: true) : nil
        let isWhole = forEachLine(in: log, containing: #""payload""#) { object in
            counter.read(object)
            old?.read(object)
        }
        guard isWhole else { return nil }
        return CodexFile(days: counter.finish(), directories: counter.directories, naive: old?.finish())
    }

    // MARK: - Files

    struct CachedFile<Value> {
        let size: Int
        let modified: Date
        let value: Value
    }

    private struct FileInfo {
        let url: URL
        let size: Int
        let modified: Date
    }

    private static func logFiles(in directory: URL, since: Date?, where include: (URL) -> Bool) -> [FileInfo] {
        let keys: [URLResourceKey] = [.fileSizeKey, .contentModificationDateKey, .isRegularFileKey]
        guard let enumerator = FileManager.default.enumerator(
            at: directory, includingPropertiesForKeys: keys, options: [.skipsHiddenFiles]
        ) else { return [] }
        var files: [FileInfo] = []
        for case let url as URL in enumerator where include(url) {
            guard let values = try? url.resourceValues(forKeys: Set(keys)), values.isRegularFile == true else { continue }
            let modified = values.contentModificationDate ?? .distantPast
            if let since, modified < since { continue }
            files.append(FileInfo(url: url, size: values.fileSize ?? 0, modified: modified))
        }
        return files
    }

    /// Keeps cached results of unchanged files, parses the rest and forgets deleted ones.
    /// `files` may leave out some that still exist; then `isComplete` is false.
    private static func refresh<Value>(
        _ cache: [String: CachedFile<Value>], files: [FileInfo], isComplete: Bool, parse: (LogContent) -> Value?
    ) -> [String: CachedFile<Value>] {
        var next = isComplete ? [:] : cache.filter { FileManager.default.fileExists(atPath: $0.key) }
        for file in files {
            let path = file.url.path
            if let cached = cache[path], cached.size == file.size, cached.modified == file.modified {
                next[path] = cached
            } else if let data = try? Data(contentsOf: file.url, options: .mappedIfSafe),
                      let value = parse(file.url.pathExtension == "zst" ? .compressed(data) : .plain(data)) {
                next[path] = CachedFile(size: file.size, modified: file.modified, value: value)
            }
        }
        return next
    }

    enum LogContent {
        case plain(Data)
        /// Zstandard, in one frame.
        case compressed(Data)
    }

    /// Calls `body` with each JSON object line that contains `needle`; the check skips
    /// most lines without parsing them. False if the log is damaged.
    private static func forEachLine(
        in log: LogContent, containing needle: String, _ body: ([String: Any]) -> Void
    ) -> Bool {
        let needle = Data(needle.utf8)
        func read(_ line: Data) {
            // The parsed objects are autoreleased: without a pool per line every line of
            // every log stays in memory until the scan ends, gigabytes on the first run.
            autoreleasepool {
                if line.range(of: needle) != nil,
                   let object = (try? JSONSerialization.jsonObject(with: line)) as? [String: Any] {
                    body(object)
                }
            }
        }
        switch log {
        case .plain(let data):
            read(data[LineSplitter.lines(in: data, read)...])
            return true
        case .compressed(let data):
            var splitter = LineSplitter()
            let isWhole = Zstandard.decode(data) { splitter.add($0, read) }
            read(splitter.rest)
            return isWhole
        }
    }
}

/// Lines of a log that arrives in pieces. Longer ones than Windows reads are left out:
/// they hold images or a tool's output, never tokens, and would have to fit into memory.
private struct LineSplitter {
    static let maxLine = 8 * 1024 * 1024

    private(set) var rest = Data()
    private var isSkipping = false

    mutating func add(_ piece: Data, _ body: (Data) -> Void) {
        var piece = piece
        if isSkipping {
            guard let end = piece.firstIndex(of: UInt8(ascii: "\n")) else { return }
            piece = piece[piece.index(after: end)...]
            isSkipping = false
        }
        rest.append(piece)
        // One line can be many pieces long: look at each byte only once.
        if piece.contains(UInt8(ascii: "\n")) {
            rest = Data(rest[Self.lines(in: rest, body)...])
        }
        if rest.count > Self.maxLine {
            rest = Data()
            isSkipping = true
        }
    }

    /// Passes on every complete line and returns where the last, incomplete one starts.
    static func lines(in data: Data, _ body: (Data) -> Void) -> Data.Index {
        var start = data.startIndex
        while start < data.endIndex, let end = data[start...].firstIndex(of: UInt8(ascii: "\n")) {
            body(data[start..<end])
            start = data.index(after: end)
        }
        return start
    }
}

private enum Zstandard {
    /// Hands out the content piece by piece, so a log never is in memory as a whole. False
    /// if the data is damaged or cut off.
    static func decode(_ data: Data, _ body: (Data) -> Void) -> Bool {
        guard let stream = ZSTD_createDStream() else { return false }
        defer { ZSTD_freeDStream(stream) }
        var piece = [UInt8](repeating: 0, count: 1 << 20)
        return data.withUnsafeBytes { source in
            var input = ZSTD_inBuffer(src: source.baseAddress, size: source.count, pos: 0)
            var left = 1
            while left != 0 {
                let before = input.pos
                let written = piece.withUnsafeMutableBytes { target -> Int? in
                    var output = ZSTD_outBuffer(dst: target.baseAddress, size: target.count, pos: 0)
                    left = ZSTD_decompressStream(stream, &output, &input)
                    return ZSTD_isError(left) == 0 ? output.pos : nil
                }
                guard let written, written > 0 || input.pos > before else { return false }
                autoreleasepool { body(Data(piece[..<written])) }
            }
            return true
        }
    }
}

/// Counts one Codex session's log, line by line.
private struct CodexCounter {
    typealias Days = ActivityReader.Days

    /// Older Codex versions do not mark where a copied log ends. They write the copy in one
    /// go when the fork starts, and stamp every line with that time.
    private static let copySeconds: TimeInterval = 10

    let clock: LocalClock
    /// Like up to 0.30: only running totals, and no regard for forks.
    let naive: Bool
    private(set) var directories: ActivityReader.DirectoryTokens = [:]
    private var days: Days = [:]
    private var directory: String?
    private var model: String?
    /// From the first header; a copied log brings its own header along.
    private var id: String?
    /// While the lines are a copy of the parent's log: until when they can be, at most.
    private var copiedUntil: Date?
    /// The last running total. Unknown at the start of a fork, which goes on from its parent's.
    private var total: TokenUsage?
    /// The growth of the total since is already counted, response by response.
    private var isRecorded = false
    private var modernCounts: [String: Int] = [:]
    private var legacyMessages: [(event: ActivityEvent, key: String?)] = []
    private var itemIDs = Set<String>()

    init(clock: LocalClock, naive: Bool = false) {
        self.clock = clock
        self.naive = naive
    }

    mutating func read(_ object: [String: Any]) {
        guard let payload = object["payload"] as? [String: Any] else { return }
        let type = object["type"] as? String
        if type == "session_meta" || type == "turn_context", let folder = payload["cwd"] as? String {
            directory = folder
        }
        if type == "turn_context" {
            if let name = payload["model"] as? String { model = name }
            return
        }
        guard let timestamp = object["timestamp"] as? String,
              let time = ISO8601DateFormatter.parseFlexible(timestamp) else { return }
        if let end = copiedUntil, time > end { copiedUntil = nil }
        switch type {
        case "session_meta": readHeader(payload, time)
        case "token_usage_record" where !naive: readRecord(payload, time)
        case "event_msg": readEvent(payload, time)
        default: break
        }
    }

    private func event(_ time: Date) -> ActivityEvent {
        let (day, hour) = clock.dayAndHour(time)
        return ActivityEvent(day: day, hour: hour, model: model)
    }

    private mutating func count(_ event: ActivityEvent) {
        days[event.day, default: DayStats()].add(event)
        if let directory, event.tokens > 0 { directories[directory, default: [:]][event.day, default: 0] += event.tokens }
    }

    private mutating func readHeader(_ payload: [String: Any], _ time: Date) {
        guard !naive, id == nil else { return }
        id = payload["id"] as? String ?? ""
        let isFork = payload["forked_from_id"] is String
        // With a base, the parent's part stays in the parent's log.
        let hasBase = payload["history_base"] is [String: Any]
        if isFork && !hasBase { copiedUntil = time.addingTimeInterval(Self.copySeconds) }
        if !isFork && !hasBase { total = TokenUsage() }
    }

    /// One response, written just before the running total that includes it. Some requests,
    /// like those that compact the context, only appear here.
    private mutating func readRecord(_ payload: [String: Any], _ time: Date) {
        isRecorded = true
        let owner = payload["thread_id"] as? String
        guard copiedUntil == nil, owner == nil || owner == id, let usage = payload["usage"] as? [String: Any] else { return }
        var event = event(time)
        event.usage = Self.usage(usage)
        if let name = payload["model"] as? String { event.model = name }
        if event.tokens > 0 { count(event) }
    }

    private mutating func readEvent(_ payload: [String: Any], _ time: Date) {
        let type = payload["type"] as? String
        switch type {
        case "thread_settings_applied":
            // A fork's own settings follow right after the copy.
            if let id, payload["thread_id"] as? String == id { copiedUntil = nil }
        case "token_count":
            if let info = payload["info"] as? [String: Any], let usage = info["total_token_usage"] as? [String: Any] {
                readTotal(Self.usage(usage), time)
            }
        case "user_message" where copiedUntil == nil, "agent_message" where copiedUntil == nil:
            var event = event(time)
            event.isMessage = true
            let role = type == "user_message" ? "user" : "agent"
            legacyMessages.append((event, (payload["message"] as? String).map { role + "|" + $0 }))
        case "item_completed" where copiedUntil == nil:
            guard let item = payload["item"] as? [String: Any], let kind = item["type"] as? String,
                  kind == "UserMessage" || kind == "AgentMessage" else { return }
            if let id = item["id"] as? String, !itemIDs.insert(id).inserted { return }
            var event = event(time)
            event.isMessage = true
            count(event)
            let parts = item["content"] as? [[String: Any]] ?? []
            let text = parts.compactMap { $0["text"] as? String }.joined()
            if !text.isEmpty { modernCounts[(kind == "UserMessage" ? "user" : "agent") + "|" + text, default: 0] += 1 }
        default:
            break
        }
    }

    private mutating func readTotal(_ usage: TokenUsage, _ time: Date) {
        // Logs without a header are read as if nothing came before them.
        let known = total ?? (naive || id == nil ? TokenUsage() : nil)
        let wasRecorded = isRecorded
        total = usage
        isRecorded = false
        guard let previous = known, !wasRecorded, copiedUntil == nil else { return }
        var event = event(time)
        // A smaller total means the count started over.
        event.usage = usage.total >= previous.total ? usage.minus(previous) : usage
        if event.tokens > 0 { count(event) }
    }

    private static func usage(_ usage: [String: Any]) -> TokenUsage {
        func count(_ key: String) -> Int { (usage[key] as? NSNumber)?.intValue ?? 0 }
        let cached = count("cached_input_tokens")
        let written = count("cache_write_input_tokens")
        return TokenUsage(
            input: max(0, count("input_tokens") - cached - written), output: count("output_tokens"),
            cacheWrite: written, cacheRead: cached
        )
    }

    /// Matches duplicate old and new representations by role and text, one occurrence at a
    /// time, so repeated identical messages stay.
    mutating func finish() -> Days {
        for (event, key) in legacyMessages {
            if let key, let count = modernCounts[key], count > 0 {
                modernCounts[key] = count - 1
            } else {
                count(event)
            }
        }
        legacyMessages = []
        return days
    }
}

/// Local day keys and hours, made once per scan: a `DateFormatter` per line is slow.
struct LocalClock {
    let formatter: DateFormatter
    let calendar: Calendar

    init(timeZone: TimeZone) {
        formatter = DayKeys.formatter(timeZone: timeZone)
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = timeZone
        self.calendar = calendar
    }

    func dayAndHour(_ date: Date) -> (DayKey, Int) {
        (formatter.string(from: date), calendar.component(.hour, from: date))
    }
}
