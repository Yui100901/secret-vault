// Run only on the disposable macOS runner. Identify the exact installed bundle.
import AppKit

let installed = URL(fileURLWithPath: CommandLine.arguments[1]).resolvingSymlinksInPath()
let identifier = CommandLine.arguments[2]
let deadline = Date().addingTimeInterval(30)
while Date() < deadline {
    RunLoop.current.run(until: Date().addingTimeInterval(0.25))
    guard let app = NSRunningApplication.runningApplications(withBundleIdentifier: identifier)
        .first(where: { $0.bundleURL?.resolvingSymlinksInPath().path == installed.path }),
          app.isFinishedLaunching, !app.isTerminated else { continue }
    RunLoop.current.run(until: Date().addingTimeInterval(2))
    guard app.terminate() else { fatalError("Installed app did not accept a normal quit") }
    while !app.isTerminated && Date() < deadline {
        RunLoop.current.run(until: Date().addingTimeInterval(0.25))
    }
    guard app.isTerminated else { fatalError("Installed app did not quit") }
    print("PASS Launch Services started the installed bundle and it quit normally")
    exit(0)
}
fatalError("Launch Services did not start the installed bundle")
