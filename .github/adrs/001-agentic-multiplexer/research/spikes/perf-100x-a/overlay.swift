// The other architecture, to put a price on it: the lines and the working lights in a clear window of their own over the
// terminal's, moved by Core Animation, so that the terminal draws nothing. Same size, four panes, two lights.
// It never takes the focus or the mouse, and goes behind every other window.     usage: overlay SECONDS HZ still|colours|work
import AppKit
let secs = Double(CommandLine.arguments[1])!, hz = Float(CommandLine.arguments[2])!, mode = CommandLine.arguments[3]
let app = NSApplication.shared; app.setActivationPolicy(.prohibited)
let size = CGRect(x: 140, y: 30, width: 1352, height: 849)
let w = NSWindow(contentRect: size, styleMask: .borderless, backing: .buffered, defer: false)
w.isOpaque = false; w.backgroundColor = .clear; w.ignoresMouseEvents = true; w.hasShadow = false
let v = NSView(frame: CGRect(origin: .zero, size: size.size)); v.wantsLayer = true; w.contentView = v
func rgb(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat) -> CGColor { NSColor(srgbRed: r / 255, green: g / 255, blue: b / 255, alpha: 1).cgColor }
let colours: [CGColor] = [rgb(168, 112, 255), rgb(0, 176, 255), rgb(255, 94, 135), rgb(168, 112, 255)]
let boxes = [CGRect(x: 3, y: 26, width: 266, height: 794), CGRect(x: 275, y: 26, width: 538, height: 794), CGRect(x: 819, y: 423, width: 530, height: 397), CGRect(x: 819, y: 26, width: 530, height: 382)]
func rate(_ a: CAAnimation) { a.repeatCount = .infinity; a.preferredFrameRateRange = CAFrameRateRange(minimum: hz, maximum: hz, preferred: hz) }
for (i, b) in boxes.enumerated() {
    let path = CGPath(roundedRect: b, cornerWidth: 6, cornerHeight: 6, transform: nil)
    let line = CAShapeLayer(); line.path = path; line.fillColor = nil; line.strokeColor = .white; line.lineWidth = 1; line.frame = v.bounds; line.contentsScale = 2
    let g = CAGradientLayer(); g.frame = v.bounds; g.colors = colours; g.startPoint = .zero; g.endPoint = CGPoint(x: 0.5, y: 0.5); g.opacity = i == 1 ? 1 : 0.5; g.mask = line
    v.layer!.addSublayer(g)
    if mode != "still" {
        let a = CAKeyframeAnimation(keyPath: "colors"); let c = Array(colours[0..<3])
        var vs: [[CGColor]] = []; for k in 0...3 { vs.append([c[k % 3], c[(k + 1) % 3], c[(k + 2) % 3], c[k % 3]]) }; a.values = vs; a.duration = 9; rate(a); g.add(a, forKey: "c")
    }
    if mode == "work" && (i == 1 || i == 2) {
        let s = CAShapeLayer(); s.path = path; s.fillColor = nil; s.strokeColor = NSColor(srgbRed: 0.7, green: 0.85, blue: 1, alpha: 1).cgColor; s.lineWidth = 1.5; s.contentsScale = 2; s.strokeEnd = 0.1; s.shadowColor = s.strokeColor; s.shadowOpacity = 0.8; s.shadowRadius = 4; s.shadowOffset = .zero
        v.layer!.addSublayer(s)
        let ends: [(String, Double, Double)] = [("strokeStart", 0, 0.9), ("strokeEnd", 0.1, 1)]
        for (k, from, to) in ends { let a = CABasicAnimation(keyPath: k); a.fromValue = from; a.toValue = to; a.duration = 10; rate(a); s.add(a, forKey: k) }
    }
}
w.orderBack(nil)
DispatchQueue.main.asyncAfter(deadline: .now() + secs) { exit(0) }
app.run()
