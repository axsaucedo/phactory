// kp: post key events to one process, and focus helpers.
// kp front                      -> pid and name of the frontmost app
// kp activate <pid>             -> bring that app forward
// kp post <pid> <spec>...       -> spec: ret, shift+ret, ctrl+opt+b, f3, text:hello, sleep:100
import AppKit
import CoreGraphics
let codes: [String: CGKeyCode] = ["a":0,"s":1,"d":2,"f":3,"h":4,"g":5,"z":6,"x":7,"c":8,"v":9,"b":11,"q":12,"w":13,"e":14,"r":15,"y":16,"t":17,"1":18,"2":19,"3":20,"4":21,"6":22,"5":23,"=":24,"9":25,"7":26,"-":27,"8":28,"0":29,"]":30,"o":31,"u":32,"[":33,"i":34,"p":35,"l":37,"j":38,"'":39,"k":40,";":41,"\\":42,",":43,"/":44,"n":45,"m":46,".":47,"`":50,
 "ret":36,"tab":48,"space":49,"bs":51,"esc":53,"left":123,"right":124,"down":125,"up":126,"home":115,"end":119,"pgup":116,"pgdn":121,"del":117,
 "f1":122,"f2":120,"f3":99,"f4":118,"f5":96,"f6":97,"f7":98,"f8":100,"f9":101,"f10":109,"f11":103,"f12":111]
let a = CommandLine.arguments
func post(_ pid: pid_t, _ e: CGEvent) { e.postToPid(pid); usleep(8000) }
switch a[1] {
case "front":
  let f = NSWorkspace.shared.frontmostApplication!; print(f.processIdentifier, f.localizedName ?? "")
case "activate":
  NSRunningApplication(processIdentifier: pid_t(a[2])!)?.activate(options: [])
  usleep(200000)
case "post":
  let pid = pid_t(a[2])!
  let src = CGEventSource(stateID: .hidSystemState)
  for spec in a.dropFirst(3) {
    if spec.hasPrefix("sleep:") { usleep(UInt32(spec.dropFirst(6))! * 1000); continue }
    if spec.hasPrefix("text:") {
      for ch in spec.dropFirst(5).utf16 {
        var c = ch
        let d = CGEvent(keyboardEventSource: src, virtualKey: 0, keyDown: true)!; d.keyboardSetUnicodeString(stringLength: 1, unicodeString: &c); post(pid, d)
        let u = CGEvent(keyboardEventSource: src, virtualKey: 0, keyDown: false)!; u.keyboardSetUnicodeString(stringLength: 1, unicodeString: &c); post(pid, u)
      }
      continue
    }
    var parts = spec.split(separator: "+").map(String.init)
    let key = parts.removeLast()
    var fl: CGEventFlags = []
    for m in parts { switch m { case "shift": fl.insert(.maskShift); case "ctrl": fl.insert(.maskControl); case "opt": fl.insert(.maskAlternate); case "cmd": fl.insert(.maskCommand); default: break } }
    if ["left","right","up","down","home","end","pgup","pgdn","del"].contains(key) || key.hasPrefix("f") && key.count > 1 { fl.insert(.maskSecondaryFn) }
    guard let kc = codes[key] else { FileHandle.standardError.write("unknown \(key)\n".data(using: .utf8)!); continue }
    let d = CGEvent(keyboardEventSource: src, virtualKey: kc, keyDown: true)!; d.flags = fl; post(pid, d)
    let u = CGEvent(keyboardEventSource: src, virtualKey: kc, keyDown: false)!; u.flags = fl; post(pid, u)
  }
default: break
}
