// front             print the pid of the app in front
// front <pid>       bring that app back in front (after our window took the focus on launch)
import AppKit
if CommandLine.arguments.count > 1, let p = Int32(CommandLine.arguments[1]) {
    NSRunningApplication(processIdentifier: p)?.activate(options: [])
    RunLoop.main.run(until: Date().addingTimeInterval(0.2))
} else { print(NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0) }
