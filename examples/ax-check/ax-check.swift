// Copyright 2026 The nexaccess-macos contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

// ax-check <pid>: checks the front window of a program for what Voice Control, Zoom and Hover
// Text need: a frame for every element, hit testing that finds the element at its centre, a
// name for every control and AXPress for everything that can be pressed. Problems are marked
// with "<--".
//
// Build: swiftc -O examples/ax-check/ax-check.swift -o target/ax-check
import ApplicationServices
import Foundation

let pid = Int32(CommandLine.arguments[1])!
let app = AXUIElementCreateApplication(pid)
func attr(_ e: AXUIElement, _ a: String) -> AnyObject? {
  var v: AnyObject?; return AXUIElementCopyAttributeValue(e, a as CFString, &v) == .success ? v : nil
}
func str(_ e: AXUIElement, _ a: String) -> String { (attr(e, a) as? String) ?? "" }
func rect(_ e: AXUIElement) -> CGRect? {
  guard let p = attr(e, "AXPosition"), let s = attr(e, "AXSize") else { return nil }
  var pt = CGPoint.zero, sz = CGSize.zero
  AXValueGetValue(p as! AXValue, .cgPoint, &pt); AXValueGetValue(s as! AXValue, .cgSize, &sz)
  return CGRect(origin: pt, size: sz)
}
func actions(_ e: AXUIElement) -> [String] { var n: CFArray?; AXUIElementCopyActionNames(e, &n); return (n as? [String]) ?? [] }
func hit(_ p: CGPoint) -> AXUIElement? { var r: AXUIElement?; return AXUIElementCopyElementAtPosition(app, Float(p.x), Float(p.y), &r) == .success ? r : nil }
func isAncestor(_ a: AXUIElement, of b: AXUIElement) -> Bool {
  var cur: AXUIElement? = b
  while let c = cur { if CFEqual(c, a) { return true }; cur = attr(c, "AXParent") as! AXUIElement? }
  return false
}
guard let windows = attr(app, "AXWindows") as? [AXUIElement], let win = windows.first else { print("no window"); exit(1) }
// The buttons AppKit draws in the title bar belong to the window, not to the program.
let titleBarButtons = ["AXCloseButton", "AXMinimizeButton", "AXFullScreenButton", "AXZoomButton"]
var problemCount = 0
func walk(_ e: AXUIElement, _ depth: Int) {
  let role = str(e, "AXRole"), sub = str(e, "AXSubrole")
  if titleBarButtons.contains(sub) { return }
  let name = [str(e, "AXTitle"), str(e, "AXDescription")].filter { !$0.isEmpty }.joined(separator: " | ")
  let labels = (attr(e, "AXUserInputLabels") as? [String]) ?? []
  var problems: [String] = []
  var hitInfo = ""
  if let r = rect(e), depth > 0 {
    if r.width <= 0 || r.height <= 0 { problems.append("empty frame") } else {
      let h = hit(CGPoint(x: r.midX, y: r.midY))
      if let h = h { if !isAncestor(e, of: h) { problems.append("hit test at centre gives \(str(h, "AXRole")) \(str(h, "AXTitle"))\(str(h, "AXDescription"))") } }
      else { problems.append("hit test failed") }
      hitInfo = "\(Int(r.minX)),\(Int(r.minY)) \(Int(r.width))x\(Int(r.height))"
    }
  }
  let acts = actions(e).filter { !$0.hasPrefix("AXShowMenu") && !$0.hasPrefix("AXScroll") }
  let pressable = ["AXButton", "AXLink", "AXCheckBox", "AXRadioButton", "AXPopUpButton", "AXMenuButton", "AXDisclosureTriangle"].contains(role)
  if pressable && !acts.contains("AXPress") { problems.append("no AXPress") }
  if (pressable || role == "AXTextField" || sub == "AXOutlineRow") && name.isEmpty && labels.isEmpty && str(e, "AXValue").isEmpty { problems.append("no name to say") }
  problemCount += problems.count
  let pad = String(repeating: "  ", count: depth)
  print("\(pad)\(role)\(sub.isEmpty ? "" : "/" + sub) \"\(name)\" labels=\(labels) actions=\(acts.map { $0.components(separatedBy: "\n").first! }) [\(hitInfo)]\(problems.isEmpty ? "" : "  <-- " + problems.joined(separator: "; "))")
  for c in (attr(e, "AXChildren") as? [AXUIElement]) ?? [] { walk(c, depth + 1) }
}
walk(win, 0)
if let f = attr(app, "AXFocusedUIElement") { let f = f as! AXUIElement; print("focused: \(str(f, "AXRole")) \(str(f, "AXTitle"))") }
print(problemCount == 0 ? "no problems" : "\(problemCount) problems")
exit(problemCount == 0 ? 0 : 1)
