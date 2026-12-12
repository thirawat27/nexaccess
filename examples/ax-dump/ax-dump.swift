// Copyright 2026 The nexaccess-macos contributors.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.

// Prints the accessibility tree of a running program as an assistive technology sees it, through
// the AXUIElement API: what Accessibility Inspector shows, without Xcode.
//
//   swiftc -O examples/ax-dump/ax-dump.swift -o target/ax-dump
//   target/ax-dump <pid>
//
// The process that runs it (Terminal, or the app that started the shell) needs the Accessibility
// permission: System Settings > Privacy & Security > Accessibility.

import ApplicationServices
import Foundation

// The attributes nexaccess-macos adds, and a few basic ones to tell nodes apart.
let interesting = [
    "AXRole", "AXSubrole", "AXRoleDescription", "AXIdentifier", "AXTitle", "AXDescription",
    "AXHelp", "AXValue", "AXTitleUIElement", "AXInvalid", "AXRowCount", "AXColumnCount",
    "AXRows", "AXColumns", "AXColumnHeaderUIElements", "AXRowHeaderUIElements", "AXVisibleCells",
    "AXRowIndexRange", "AXColumnIndexRange", "AXIndex", "AXExpanded", "AXDisclosing",
    "AXDisclosureLevel", "AXCustomActions", "AXCustomRotors", "AXLinkedUIElements",
]

func attribute(_ element: AXUIElement, _ name: String) -> AnyObject? {
    var value: AnyObject?
    guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else {
        return nil
    }
    return value
}

func names(_ element: AXUIElement) -> [String] {
    var names: CFArray?
    guard AXUIElementCopyAttributeNames(element, &names) == .success else { return [] }
    return (names as? [String]) ?? []
}

func parameterizedNames(_ element: AXUIElement) -> [String] {
    var names: CFArray?
    guard AXUIElementCopyParameterizedAttributeNames(element, &names) == .success else { return [] }
    return (names as? [String]) ?? []
}

func actions(_ element: AXUIElement) -> [String] {
    var names: CFArray?
    guard AXUIElementCopyActionNames(element, &names) == .success else { return [] }
    return (names as? [String]) ?? []
}

/// A short name for an element, to show where a relation points.
func brief(_ element: AXUIElement) -> String {
    let role = attribute(element, "AXRole") as? String ?? "?"
    let id = attribute(element, "AXIdentifier") as? String
    let title = attribute(element, "AXTitle") as? String
    let value = attribute(element, "AXValue")
    let text = title.flatMap { $0.isEmpty ? nil : $0 } ?? (value as? String) ?? ""
    return "<\(role)\(id.map { " #\($0)" } ?? "") \"\(text)\">"
}

func describe(_ value: AnyObject) -> String {
    if CFGetTypeID(value) == AXUIElementGetTypeID() {
        return brief(value as! AXUIElement)
    }
    if CFGetTypeID(value) == AXValueGetTypeID() {
        let axValue = value as! AXValue
        if AXValueGetType(axValue) == .cfRange {
            var range = CFRange()
            AXValueGetValue(axValue, .cfRange, &range)
            return "{\(range.location), \(range.length)}"
        }
        return "\(axValue)"
    }
    if let array = value as? [AnyObject] {
        return "[" + array.map(describe).joined(separator: ", ") + "]"
    }
    if let number = value as? NSNumber {
        return number.stringValue
    }
    if let string = value as? String {
        return "\"\(string)\""
    }
    // NSAccessibilityCustomAction and other objects come over as dictionaries or opaque values.
    return String(describing: value).replacingOccurrences(of: "\n", with: " ")
}

func dump(_ element: AXUIElement, depth: Int) {
    let indent = String(repeating: "  ", count: depth)
    let available = Set(names(element))
    var parts: [String] = []
    for name in interesting {
        // AXInvalid is a custom attribute: it is read on request even when it is not listed.
        guard available.contains(name) || name == "AXInvalid" else { continue }
        guard let value = attribute(element, name) else { continue }
        if let string = value as? String, string.isEmpty { continue }
        let short = name.hasPrefix("AX") ? String(name.dropFirst(2)) : name
        parts.append("\(short)=\(describe(value))")
    }
    print(indent + parts.joined(separator: " "))
    let parameterized = parameterizedNames(element).filter {
        $0 == "AXCellForColumnAndRow" || $0 == "AXUIElementsForSearchPredicate"
    }
    if !parameterized.isEmpty {
        print(indent + "  parameterized: " + parameterized.joined(separator: ", "))
    }
    let actionNames = actions(element)
    if !actionNames.isEmpty {
        print(indent + "  actions: " + actionNames.joined(separator: ", "))
    }
    if let children = attribute(element, "AXChildren") as? [AXUIElement] {
        for child in children {
            dump(child, depth: depth + 1)
        }
    }
}

/// The cell `AXCellForColumnAndRow` gives for each column and row of a table.
func cellGrid(_ table: AXUIElement) {
    guard let rows = attribute(table, "AXRowCount") as? Int,
          let columns = attribute(table, "AXColumnCount") as? Int else { return }
    print("cells of \(brief(table)), \(rows) rows x \(columns) columns:")
    for row in 0..<rows {
        var line: [String] = []
        for column in 0..<columns {
            let indices = [column, row] as CFArray
            var cell: AnyObject?
            let error = AXUIElementCopyParameterizedAttributeValue(
                table, "AXCellForColumnAndRow" as CFString, indices, &cell)
            line.append(error == .success && cell != nil ? describe(cell!) : "(\(error.rawValue))")
        }
        print("  row \(row): " + line.joined(separator: " | "))
    }
}

func findTables(_ element: AXUIElement, _ out: inout [AXUIElement]) {
    if attribute(element, "AXRole") as? String == "AXTable" {
        out.append(element)
    }
    if let children = attribute(element, "AXChildren") as? [AXUIElement] {
        for child in children {
            findTables(child, &out)
        }
    }
}

guard CommandLine.arguments.count == 2, let pid = Int32(CommandLine.arguments[1]) else {
    FileHandle.standardError.write("usage: ax-dump <pid>\n".data(using: .utf8)!)
    exit(2)
}
guard AXIsProcessTrusted() else {
    FileHandle.standardError.write(
        "not trusted: give this process the Accessibility permission\n".data(using: .utf8)!)
    exit(1)
}
let app = AXUIElementCreateApplication(pid)
guard let windows = attribute(app, "AXWindows") as? [AXUIElement], !windows.isEmpty else {
    FileHandle.standardError.write("no windows for pid \(pid)\n".data(using: .utf8)!)
    exit(1)
}
for window in windows {
    dump(window, depth: 0)
    var tables: [AXUIElement] = []
    findTables(window, &tables)
    tables.forEach(cellGrid)
}
