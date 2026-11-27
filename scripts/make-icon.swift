// Renders the RAD app icon into an .iconset folder.
// Usage: swift scripts/make-icon.swift <out.iconset> && iconutil -c icns <out.iconset> -o assets/AppIcon.icns
import AppKit

let out = CommandLine.arguments[1]
try? FileManager.default.createDirectory(atPath: out, withIntermediateDirectories: true)

func render(_ size: Int) -> Data {
    let s = CGFloat(size)
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8,
                               samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                               colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let rect = NSRect(x: s * 0.1, y: s * 0.1, width: s * 0.8, height: s * 0.8)
    let path = NSBezierPath(roundedRect: rect, xRadius: s * 0.18, yRadius: s * 0.18)
    NSGradient(starting: NSColor(calibratedRed: 0.10, green: 0.12, blue: 0.18, alpha: 1),
               ending: NSColor(calibratedRed: 0.18, green: 0.24, blue: 0.38, alpha: 1))!.draw(in: path, angle: -90)
    // Three panes: Browse, Terminal, Review.
    let colors = [NSColor.systemBlue, NSColor.systemGreen, NSColor.systemOrange]
    for (i, c) in colors.enumerated() {
        let w = s * 0.18, gap = s * 0.05
        let x = s * 0.5 - (3 * w + 2 * gap) / 2 + CGFloat(i) * (w + gap)
        let bar = NSBezierPath(roundedRect: NSRect(x: x, y: s * 0.42, width: w, height: s * 0.30),
                               xRadius: s * 0.03, yRadius: s * 0.03)
        c.withAlphaComponent(0.9).setFill()
        bar.fill()
    }
    let text = NSAttributedString(string: "RAD", attributes: [
        .font: NSFont.systemFont(ofSize: s * 0.14, weight: .heavy),
        .foregroundColor: NSColor.white,
    ])
    let ts = text.size()
    text.draw(at: NSPoint(x: (s - ts.width) / 2, y: s * 0.2))
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

for base in [16, 32, 128, 256, 512] {
    try! render(base).write(to: URL(fileURLWithPath: "\(out)/icon_\(base)x\(base).png"))
    try! render(base * 2).write(to: URL(fileURLWithPath: "\(out)/icon_\(base)x\(base)@2x.png"))
}
