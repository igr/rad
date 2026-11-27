// Builds the RAD app icon set from the source artwork.
// Usage: swift scripts/make-icon.swift assets/rad-icon.png <out.iconset> && iconutil -c icns <out.iconset> -o assets/AppIcon.icns
//
// The source's see-through margin has stray specks: only the rounded square (the opaque area that
// holds the center, plus its soft edge) is kept, and the square is made fully opaque. The square
// is scaled to 824 of 1024 px, the macOS app icon grid.
import AppKit

let source = CommandLine.arguments[1]
let out = CommandLine.arguments[2]
guard let image = NSImage(contentsOfFile: source),
      let cg = image.cgImage(forProposedRect: nil, context: nil, hints: nil)
else { fatalError("cannot read \(source)") }

// Premultiplied RGBA, first row at the top.
let w = cg.width, h = cg.height
var px = [UInt8](repeating: 0, count: w * h * 4)
let space = CGColorSpaceCreateDeviceRGB()
let info = CGImageAlphaInfo.premultipliedLast.rawValue
let src = CGContext(data: &px, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                    space: space, bitmapInfo: info)!
src.draw(cg, in: CGRect(x: 0, y: 0, width: w, height: h))
func alpha(_ i: Int) -> UInt8 { px[i * 4 + 3] }

// The square: opaque pixels (alpha >= 192) connected to the center.
var inside = [Bool](repeating: false, count: w * h)
var stack = [(h / 2) * w + w / 2]
while let i = stack.popLast() {
    if inside[i] || alpha(i) < 192 { continue }
    inside[i] = true
    let x = i % w, y = i / w
    if x > 0 { stack.append(i - 1) }
    if x < w - 1 { stack.append(i + 1) }
    if y > 0 { stack.append(i - w) }
    if y < h - 1 { stack.append(i + w) }
}

// Keep the square's soft edge (2 px around it) as it is; clear everything else.
let edge = 2
var minX = w, maxX = 0, minY = h, maxY = 0
for y in 0..<h {
    for x in 0..<w {
        let i = y * w + x
        if inside[i] {
            // Fully opaque: undo the premultiplication.
            let a = Int(alpha(i))
            for c in 0..<3 { px[i * 4 + c] = UInt8(min(255, Int(px[i * 4 + c]) * 255 / a)) }
            px[i * 4 + 3] = 255
            minX = min(minX, x); maxX = max(maxX, x); minY = min(minY, y); maxY = max(maxY, y)
            continue
        }
        var near = false
        for dy in -edge...edge where !near {
            for dx in -edge...edge {
                let nx = x + dx, ny = y + dy
                if nx >= 0, nx < w, ny >= 0, ny < h, inside[ny * w + nx] { near = true; break }
            }
        }
        if !near { for c in 0..<4 { px[i * 4 + c] = 0 } }
    }
}
let clean = src.makeImage()!

// The 1024 px master: the square is 824 px, centered.
let side = CGFloat(max(maxX - minX + 1, maxY - minY + 1))
let scale = 824 / side
let centerX = CGFloat(minX + maxX + 1) / 2, centerY = CGFloat(minY + maxY + 1) / 2
func render(_ size: Int) -> Data {
    let s = CGFloat(size) / 1024
    let ctx = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
                        space: space, bitmapInfo: info)!
    ctx.interpolationQuality = .high
    // CoreGraphics puts y = 0 at the bottom; the pixel rows above are top-down.
    let rect = CGRect(x: (512 - centerX * scale) * s,
                      y: (512 - (CGFloat(h) - centerY) * scale) * s,
                      width: CGFloat(w) * scale * s, height: CGFloat(h) * scale * s)
    ctx.draw(clean, in: rect)
    return NSBitmapImageRep(cgImage: ctx.makeImage()!).representation(using: .png, properties: [:])!
}

try? FileManager.default.createDirectory(atPath: out, withIntermediateDirectories: true)
for base in [16, 32, 128, 256, 512] {
    try! render(base).write(to: URL(fileURLWithPath: "\(out)/icon_\(base)x\(base).png"))
    try! render(base * 2).write(to: URL(fileURLWithPath: "\(out)/icon_\(base)x\(base)@2x.png"))
}
