import CoreGraphics
import Foundation
let d = CGSessionCopyCurrentDictionary() as? [String: Any] ?? [:]
for k in ["CGSSessionScreenIsLocked", "kCGSSessionOnConsoleKey", "kCGSessionLoginDoneKey"] { print(k, d[k] ?? "nil") }
let main = CGMainDisplayID()
print("display asleep:", CGDisplayIsAsleep(main), "active:", CGDisplayIsActive(main), "online:", CGDisplayIsOnline(main))
print("bounds:", CGDisplayBounds(main), "pixels:", CGDisplayPixelsWide(main), "x", CGDisplayPixelsHigh(main))
if let mode = CGDisplayCopyDisplayMode(main) { print("mode:", mode.width, "x", mode.height, "pixel", mode.pixelWidth, "x", mode.pixelHeight) }
print("preflight screen capture access:", CGPreflightScreenCaptureAccess())
var n: UInt32 = 0; CGGetActiveDisplayList(0, nil, &n); print("active displays:", n)
