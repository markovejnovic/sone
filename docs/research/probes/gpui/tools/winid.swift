// Usage: winid <owner-name-or-pid>  -> prints "<windowid> x y w h" for each on-screen window of that owner.
import CoreGraphics
import Foundation
let arg = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : ""
let opts: CGWindowListOption = [.optionAll]
guard let list = CGWindowListCopyWindowInfo(opts, kCGNullWindowID) as? [[String: Any]] else { exit(1) }
for w in list {
    let owner = w[kCGWindowOwnerName as String] as? String ?? ""
    let pid = w[kCGWindowOwnerPID as String] as? Int ?? -1
    let layer = w[kCGWindowLayer as String] as? Int ?? -1
    guard owner == arg || String(pid) == arg else { continue }
    let id = w[kCGWindowNumber as String] as? Int ?? 0
    let b = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
    let onscreen = w[kCGWindowIsOnscreen as String] as? Bool ?? false
    let name = w[kCGWindowName as String] as? String ?? ""
    print("\(id) \(b["X"] ?? 0) \(b["Y"] ?? 0) \(b["Width"] ?? 0) \(b["Height"] ?? 0) layer=\(layer) onscreen=\(onscreen) name=\(name)")
}
