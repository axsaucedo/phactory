// phactory-notify: spike of the smallest notification helper for phactory. A background app (no Dock icon)
// that posts one banner per pane and runs a command when the banner is clicked. It holds no logic: the daemon
// decides what to say; this only shows it and reports the click.
//
//   PhactoryNotify --status                     print the permission (never prompts)
//   PhactoryNotify --request                    ask once; waits up to 90 s for the answer (macOS answers "no" early)
//   PhactoryNotify --post <id> <title> <subtitle> <body> <thread> <click-command>
//                                               post or replace the banner <id> (one id per pane), then quit soon
//   PhactoryNotify --clear <id|all>             withdraw a banner (the pane was focused or its state changed)
//   (no args)                                   macOS relaunched us because a banner was clicked: run its command
//
// Started through `open -g -n PhactoryNotify.app --args ...` so LaunchServices knows the bundle; a click relaunches it.
import AppKit
import Foundation
import UserNotifications

let center = UNUserNotificationCenter.current()
let args = CommandLine.arguments
let logPath = NSHomeDirectory() + "/.r4-notify.log"

func log(_ s: String) {
    let line = String(format: "%.3f", Date().timeIntervalSince1970) + " pid=\(getpid()) \(s)\n"
    if let h = FileHandle(forWritingAtPath: logPath) { h.seekToEndOfFile(); h.write(line.data(using: .utf8)!); h.closeFile() }
    else { FileManager.default.createFile(atPath: logPath, contents: line.data(using: .utf8)) }
}

func arg(_ name: String, _ n: Int = 1) -> [String]? {
    guard let i = args.firstIndex(of: name), i + n < args.count else { return nil }
    return Array(args[(i + 1)...(i + n)])
}

final class App: NSObject, NSApplicationDelegate, UNUserNotificationCenterDelegate {
    func quit(after s: Double) {
        DispatchQueue.main.asyncAfter(deadline: .now() + s) { log("quit"); NSApp.terminate(nil) }
    }

    func applicationDidFinishLaunching(_ n: Notification) {
        // "Go to pane" brings nothing to the front by itself; the click command does (open -a Ghostty; ph focus ...).
        let go = UNNotificationAction(identifier: "go", title: "Go to pane", options: [])
        let mute = UNNotificationAction(identifier: "mute", title: "Mute this pane 1h", options: [])
        center.setNotificationCategories([UNNotificationCategory(identifier: "pane", actions: [go, mute], intentIdentifiers: [], options: [])])

        if args.contains("--status") { return status() }
        if args.contains("--request") { return request() }
        if let a = arg("--clear") {
            if a[0] == "all" { center.removeAllDeliveredNotifications() } else { center.removeDeliveredNotifications(withIdentifiers: [a[0]]) }
            log("cleared \(a[0])"); return quit(after: 1)
        }
        if let a = arg("--post", 6) { return post(id: a[0], title: a[1], subtitle: a[2], body: a[3], thread: a[4], cmd: a[5]) }
        if args.contains("--list") {
            center.getDeliveredNotifications { ns in
                for x in ns { print(x.request.identifier, x.request.content.threadIdentifier, x.request.content.body) }
                DispatchQueue.main.async { NSApp.terminate(nil) }
            }
            return
        }
        log("launched with no arguments (a click)")
        quit(after: 10)
    }

    func status() {
        center.getNotificationSettings { s in
            let names = ["notDetermined", "denied", "authorized", "provisional", "ephemeral"]
            let set = { (x: UNNotificationSetting) in ["notSupported", "disabled", "enabled"][x.rawValue] }
            let line = "bundle=\(Bundle.main.bundleIdentifier ?? "-") auth=\(names[s.authorizationStatus.rawValue]) alert=\(set(s.alertSetting)) style=\(s.alertStyle.rawValue) sound=\(set(s.soundSetting)) timeSensitive=\(set(s.timeSensitiveSetting))"
            print(line); log("status " + line)
            DispatchQueue.main.async { NSApp.terminate(nil) }
        }
    }

    // macOS answers requestAuthorization with "not allowed" about 3 s after the prompt appears, while the prompt is
    // still on screen (found in an earlier spike). So the first answer is not final: poll.
    func request() {
        center.requestAuthorization(options: [.alert, .sound]) { ok, err in
            log("requestAuthorization first answer ok=\(ok) err=\(err.map { "\($0)" } ?? "none")")
            self.poll(45)
        }
    }

    func poll(_ left: Int) {
        center.getNotificationSettings { s in
            log("poll auth=\(s.authorizationStatus.rawValue)")
            if s.authorizationStatus == .authorized || left <= 0 || s.authorizationStatus == .denied && left < 40 {
                print("auth=\(s.authorizationStatus.rawValue)")
                DispatchQueue.main.async { NSApp.terminate(nil) }
                return
            }
            DispatchQueue.global().asyncAfter(deadline: .now() + 2) { self.poll(left - 1) }
        }
    }

    func post(id: String, title: String, subtitle: String, body: String, thread: String, cmd: String) {
        let c = UNMutableNotificationContent()
        c.title = title; c.subtitle = subtitle; c.body = body
        c.threadIdentifier = thread          // banners group per project in Notification Center
        c.categoryIdentifier = "pane"
        c.userInfo = ["cmd": cmd, "id": id]
        // Same identifier = the old banner for this pane is replaced, not stacked.
        center.add(UNNotificationRequest(identifier: id, content: c, trigger: nil)) { err in
            log("posted \(id) err=\(err.map { "\($0)" } ?? "none")")
        }
        quit(after: 3)
    }

    func userNotificationCenter(_ c: UNUserNotificationCenter, willPresent n: UNNotification,
                                withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void) {
        done([.banner, .list])
    }

    func userNotificationCenter(_ c: UNUserNotificationCenter, didReceive r: UNNotificationResponse,
                                withCompletionHandler done: @escaping () -> Void) {
        let u = r.notification.request.content.userInfo
        log("click action=\(r.actionIdentifier) id=\(u["id"] ?? "")")
        if r.actionIdentifier == UNNotificationDefaultActionIdentifier || r.actionIdentifier == "go", let cmd = u["cmd"] as? String, !cmd.isEmpty {
            let p = Process(); p.executableURL = URL(fileURLWithPath: "/bin/sh"); p.arguments = ["-c", cmd]
            try? p.run(); p.waitUntilExit()
            log("ran click command, exit \(p.terminationStatus)")
        }
        done()
        quit(after: 2)
    }
}

let app = NSApplication.shared
let delegate = App()
center.delegate = delegate   // before launch finishes, so a relaunch by a click is delivered
app.delegate = delegate
app.setActivationPolicy(.accessory)
app.run()
