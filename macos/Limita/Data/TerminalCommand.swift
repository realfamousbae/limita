import Foundation

/// The `limita` command, which ships inside the app, and the link that puts it on PATH.
/// The installer makes that link; whoever updated from an older Limita adds it in Settings.
struct TerminalCommand: Sendable {
    /// Not `Contents/MacOS`: `limita` and `Limita` are the same name on most Mac disks.
    static let pathInApp = "Contents/Helpers/limita"
    /// Stays valid when an update replaces the app.
    static let link = URL(fileURLWithPath: "/usr/local/bin/limita")

    enum Status: Equatable {
        /// This build has no command, e.g. one made by `swift build`.
        case unavailable
        case missing
        case installed
        /// Something else already has this name.
        case taken
    }

    var app = Bundle.main.bundleURL
    var link = TerminalCommand.link

    static var bundled: URL? { TerminalCommand().executable }

    var executable: URL? {
        let url = app.appendingPathComponent(Self.pathInApp)
        return FileManager.default.isExecutableFile(atPath: url.path) ? url : nil
    }

    var status: Status {
        guard let executable else { return .unavailable }
        let target = try? FileManager.default.destinationOfSymbolicLink(atPath: link.path)
        guard let target else {
            return FileManager.default.fileExists(atPath: link.path) ? .taken : .missing
        }
        if URL(fileURLWithPath: target).standardizedFileURL == executable.standardizedFileURL { return .installed }
        // A link to a Limita that has moved or was deleted since may be replaced.
        return target.hasSuffix("/Limita.app/" + Self.pathInApp) ? .missing : .taken
    }

    /// Asks for an administrator's password; returns what went wrong, or nil. Blocks.
    func install() -> String? {
        guard let executable, status == .missing else { return nil }
        // A copy macOS runs from a temporary path, or one on a disk image, will be gone.
        guard AppUpdater.canReplace(app) else { return "Move Limita to Applications first." }

        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
        // The paths go in as arguments, so nothing in them is read as code.
        process.arguments = ["-e", """
            on run argv
                set target to quoted form of item 1 of argv
                set link to quoted form of item 2 of argv
                set folder to quoted form of item 3 of argv
                do shell script "mkdir -p " & folder & " && ln -sfn " & target & " " & link with administrator privileges
            end run
            """, executable.path, link.path, link.deletingLastPathComponent().path]
        process.standardOutput = FileHandle.nullDevice
        process.standardError = FileHandle.nullDevice
        do { try process.run() } catch { return "Could not ask for permission." }
        process.waitUntilExit()
        return status == .installed ? nil : "The command was not added."
    }
}
