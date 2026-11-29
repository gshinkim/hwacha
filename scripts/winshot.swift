// Usage: swift scripts/winshot.swift <pid> <out.png> -- captures only that process's largest window.
import CoreGraphics; import Foundation
let pid = Int32(CommandLine.arguments[1])!
let list = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as! [[String: Any]]
let wins = list.filter { ($0[kCGWindowOwnerPID as String] as? Int32) == pid && ($0[kCGWindowLayer as String] as? Int) == 0 }
let best = wins.max { a, b in
  let ra = a[kCGWindowBounds as String] as! [String: Double], rb = b[kCGWindowBounds as String] as! [String: Double]
  return ra["Width"]! * ra["Height"]! < rb["Width"]! * rb["Height"]! }
guard let w = best else { print("no window"); exit(1) }
print(w[kCGWindowNumber as String]!)
