import AppKit
import ApplicationServices
import Foundation
import Vision

struct SmokeError: Error, CustomStringConvertible {
    let description: String
    init(_ message: String) { description = message }
}

struct VisibleText {
    let text: String
    let bounds: CGRect
    var point: CGPoint { CGPoint(x: bounds.midX, y: bounds.midY) }
}

let pid = pid_t(CommandLine.arguments[1])!
let appElement = AXUIElementCreateApplication(pid)
let report = URL(fileURLWithPath: CommandLine.arguments[2])
let screenshot = report.appendingPathComponent("latest.png")
let pause = { (seconds: TimeInterval) in Thread.sleep(forTimeInterval: seconds) }
let smokeMode = ProcessInfo.processInfo.environment["THOR_SMOKE_MODE"] ?? "full"
let referenceAddress = smokeMode == "address-reference"
guard ["full", "address-candidate", "address-reference"].contains(smokeMode) else {
    print("Unknown Thor smoke mode: \(smokeMode)")
    exit(1)
}

func normalized(_ string: String) -> String {
    string.lowercased().trimmingCharacters(in: .whitespacesAndNewlines)
}

func attribute<T>(_ element: AXUIElement, _ name: String) -> T? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
    return value as? T
}

func accessibleElement(in root: AXUIElement = appElement, matching predicate: (AXUIElement) -> Bool) -> AXUIElement? {
    var pending = [root]
    var visited = Set<CFHashCode>()
    while let element = pending.popLast(), visited.count < 3000 {
        if !visited.insert(CFHash(element)).inserted { continue }
        if predicate(element) { return element }
        let children: [AXUIElement] = attribute(element, "AXChildren") ?? []
        pending.append(contentsOf: children.reversed())
    }
    return nil
}

func accessibleControl(_ name: String, role: String? = nil, prefix: Bool = false) -> AXUIElement? {
    accessibleElement { element in
        let labels: [String] = ["AXTitle", "AXDescription"].compactMap { attribute(element, $0) }
        let actualRole: String? = attribute(element, "AXRole")
        return (role == nil || role == actualRole) && labels.contains {
            $0 == name || (prefix && $0.hasPrefix(name + " "))
                || (name == defaultAddressName && $0.hasPrefix(name + " · "))
        }
    }
}

func hasPressAction(_ element: AXUIElement) -> Bool {
    var actions: CFArray?
    guard AXUIElementCopyActionNames(element, &actions) == .success,
          let names = actions as? [String] else { return false }
    return names.contains(kAXPressAction)
}

func waitForControl(_ name: String, role: String? = nil, prefix: Bool = false) throws -> AXUIElement {
    let deadline = Date().addingTimeInterval(8)
    repeat {
        if let control = accessibleControl(name, role: role, prefix: prefix) { return control }
        pause(0.2)
    } while Date() < deadline
    throw SmokeError("Could not find accessible control '\(name)'")
}

func accessibleBounds(_ element: AXUIElement) -> CGRect? {
    guard let position: AXValue = attribute(element, "AXPosition"),
          let size: AXValue = attribute(element, "AXSize") else { return nil }
    var point = CGPoint.zero
    var extent = CGSize.zero
    guard AXValueGetValue(position, .cgPoint, &point), AXValueGetValue(size, .cgSize, &extent),
          extent.width > 0, extent.height > 0 else { return nil }
    return CGRect(origin: point, size: extent)
}

func accessiblePoint(_ name: String, role: String? = nil) -> CGPoint? {
    guard let element = accessibleControl(name, role: role), let bounds = accessibleBounds(element) else { return nil }
    return CGPoint(x: bounds.midX, y: bounds.midY)
}

func waitForAccessibleText(_ text: String, in root: AXUIElement = appElement) throws {
    let deadline = Date().addingTimeInterval(8)
    repeat {
        if accessibleElement(in: root, matching: { element in
            let value: String? = attribute(element, "AXValue")
            return value?.contains(text) == true
        }) != nil { return }
        pause(0.2)
    } while Date() < deadline
    throw SmokeError("Expected accessible content '\(text)'")
}

func waitForHeading(_ text: String) throws {
    let deadline = Date().addingTimeInterval(8)
    repeat {
        if accessibleElement(matching: { element in
            let role: String? = attribute(element, "AXRole")
            return role == "AXHeading" && accessibleElement(in: element, matching: { child in
                ["AXTitle", "AXDescription", "AXValue"].contains { key in
                    let value: String? = attribute(child, key)
                    return value == text
                }
            }) != nil
        }) != nil { return }
        pause(0.2)
    } while Date() < deadline
    throw SmokeError("Expected accessible heading '\(text)'")
}

func pressControl(_ name: String, prefix: Bool = false) throws {
    let deadline = Date().addingTimeInterval(8)
    repeat {
        if let control = accessibleControl(name, prefix: prefix), hasPressAction(control),
           let enabled: Bool = attribute(control, "AXEnabled"), enabled {
            guard AXUIElementPerformAction(control, kAXPressAction as CFString) == .success else {
                throw SmokeError("Could not press accessible button '\(name)'")
            }
            return
        }
        pause(0.2)
    } while Date() < deadline
    throw SmokeError("Accessible button '\(name)' stayed disabled")
}

func capture() throws -> [VisibleText] {
    let command = Process()
    command.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
    command.arguments = ["-x", "-m", screenshot.path]
    try command.run()
    command.waitUntilExit()
    guard command.terminationStatus == 0 else {
        throw SmokeError("screencapture exited with \(command.terminationStatus)")
    }
    let request = VNRecognizeTextRequest()
    request.recognitionLevel = .accurate
    request.usesLanguageCorrection = false
    try VNImageRequestHandler(url: screenshot, options: [:]).perform([request])
    let display = CGDisplayBounds(CGMainDisplayID())
    return (request.results ?? []).compactMap { observation in
        guard let text = observation.topCandidates(1).first?.string else { return nil }
        let rect = observation.boundingBox
        return VisibleText(
            text: text,
            bounds: CGRect(
                x: display.minX + rect.minX * display.width,
                y: display.minY + (1 - rect.maxY) * display.height,
                width: rect.width * display.width,
                height: rect.height * display.height
            )
        )
    }.sorted { $0.point.y < $1.point.y }
}

func matches(_ text: String, exact: Bool = false, timeout: TimeInterval = 10) throws -> VisibleText {
    let end = Date().addingTimeInterval(timeout)
    let needle = normalized(text)
    var latest: [VisibleText] = []
    repeat {
        latest = try capture()
        if try declineRunnerNetworkPrompt(latest) {
            pause(0.5)
            continue
        }
        if let found = latest.first(where: {
            let candidate = normalized($0.text)
            return exact ? candidate == needle : candidate.contains(needle)
        }) {
            return found
        }
        pause(0.4)
    } while Date() < end
    throw SmokeError("Expected '\(text)'. Visible lines: \(latest.map(\.text).joined(separator: " | "))")
}

func requireThorForeground(for action: String) throws {
    if NSWorkspace.shared.frontmostApplication?.processIdentifier == pid { return }
    if ProcessInfo.processInfo.environment["GITHUB_ACTIONS"] == "true" {
        for _ in 0..<3 {
            let visible = try capture()
            guard try declineRunnerNetworkPrompt(visible) else { break }
            pause(0.5)
            _ = NSRunningApplication(processIdentifier: pid)?.activate(options: [.activateIgnoringOtherApps])
            pause(0.3)
            if NSWorkspace.shared.frontmostApplication?.processIdentifier == pid { return }
        }
    }
    throw SmokeError("Thor was not in the foreground for \(action)")
}

func key(_ code: CGKeyCode, _ flags: CGEventFlags = []) throws {
    try requireThorForeground(for: "key event \(code)")
    for down in [true, false] {
        guard let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down) else {
            throw SmokeError("Unable to create key event \(code)")
        }
        event.flags = flags
        event.post(tap: .cghidEventTap)
    }
    pause(0.2)
}

func click(_ point: CGPoint) throws {
    try requireThorForeground(for: "the mouse event")
    try postClick(point)
}

func declineRunnerNetworkPrompt(_ visible: [VisibleText]) throws -> Bool {
    guard ProcessInfo.processInfo.environment["GITHUB_ACTIONS"] == "true" else { return false }
    let lines = visible.map { normalized($0.text) }
    let hostedRunner = lines.contains { $0.contains("hosted-compute-") }
        && lines.contains { $0.contains("devices on local networks") }
    let pythonFixture = lines.contains { $0.hasPrefix("allow ") && $0.contains("python") && $0.hasSuffix("to find devices") }
        && lines.contains("on local networks?")
    guard hostedRunner || pythonFixture,
          let decline = visible.first(where: {
              normalized($0.text).filter { !$0.isWhitespace && $0 != "'" && $0 != "’" } == "dontallow"
          }) else { return false }
    try postClick(decline.point)
    print("Declined the hosted runner's local-network permission request")
    return true
}

func postClick(_ point: CGPoint) throws {
    for kind: CGEventType in [.mouseMoved, .leftMouseDown, .leftMouseUp] {
        guard let event = CGEvent(mouseEventSource: nil, mouseType: kind, mouseCursorPosition: point, mouseButton: .left) else {
            throw SmokeError("Unable to create mouse event")
        }
        let modifiers = event.flags.intersection([.maskCommand, .maskShift, .maskControl, .maskAlternate])
        if kind == .leftMouseDown && !modifiers.isEmpty {
            print("Cleared inherited mouse modifiers \(modifiers.rawValue)")
        }
        event.flags = []
        event.post(tap: .cghidEventTap)
        pause(0.08)
    }
    pause(0.3)
}

func clickText(_ text: String, exact: Bool = false, offsetY: CGFloat = 0) throws {
    let target = try matches(text, exact: exact).point
    try click(CGPoint(x: target.x, y: target.y + offsetY))
}

func clickControl(_ name: String, visibleText: String, role: String? = nil, offsetY: CGFloat = 0) throws {
    if let point = accessiblePoint(name, role: role) {
        try click(point)
    } else {
        try clickText(visibleText, offsetY: offsetY)
    }
}

func paste(_ text: String) throws {
    NSPasteboard.general.clearContents()
    guard NSPasteboard.general.setString(text, forType: .string) else {
        throw SmokeError("Unable to set fixture clipboard")
    }
    try key(9, .maskCommand)
}

func replace(_ text: String) throws {
    try key(0, .maskCommand)
    try paste(text)
}

func toolbox(_ query: String, _ choice: String, clickChoice: Bool = false, accessibleChoice: String? = nil) throws {
    try key(53)
    try key(40, [.maskCommand, .maskShift])
    _ = try waitForControl("Search toolbox")
    try paste(query)
    if clickChoice {
        if let accessibleChoice {
            _ = try waitForControl(accessibleChoice)
            try clickControl(accessibleChoice, visibleText: choice)
        } else {
            try clickText(choice, exact: true)
        }
    } else {
        _ = try matches(choice, exact: true)
        try key(36)
    }
}

let defaultAddressName = "Address — Default identity"

func addressValue(_ control: AXUIElement) -> String? {
    let prefix = defaultAddressName + " · "
    for key in ["AXTitle", "AXDescription"] {
        if let label: String = attribute(control, key), label.hasPrefix(prefix) {
            return String(label.dropFirst(prefix.count))
        }
    }
    return attribute(control, "AXValue")
}

func currentAddress() throws -> String? {
    addressValue(try waitForControl(defaultAddressName))
}

func waitForAddressValue(_ expected: String?, editing: Bool = false) throws -> AXUIElement {
    let deadline = Date().addingTimeInterval(8)
    var lastValue: String?
    repeat {
        if let control = accessibleControl(defaultAddressName, role: editing ? "AXTextField" : nil) {
            lastValue = addressValue(control)
            let focused: Bool? = attribute(control, "AXFocused")
            let focusedElement: AXUIElement? = attribute(appElement, "AXFocusedUIElement")
            let isFocused = focused == true || focusedElement.map { CFEqual(control, $0) } == true
            if (expected == nil || lastValue == expected) && (!editing || isFocused) { return control }
        }
        pause(0.2)
    } while Date() < deadline
    throw SmokeError("Expected \(editing ? "focused editor" : "address") '\(expected ?? "with any value")', got '\(lastValue ?? "missing")'")
}

func assertFixtureNavigation(_ page: String) throws {
    try waitForHeading("Fixture \(page.capitalized)")
    _ = try waitForAddressValue("http://127.0.0.1:64791/\(page).html")
}

func submitFixtureAddress(_ page: String) throws {
    let url = "http://127.0.0.1:64791/\(page).html"
    try replace(url)
    _ = try waitForAddressValue(url, editing: true)
    try key(36)
    try assertFixtureNavigation(page)
}

func navigate(_ page: String, byClick: Bool = false) throws {
    if byClick {
        try clickControl("Address — Default identity", visibleText: "Enter a URL or localhost address")
    } else {
        try key(37, .maskCommand)
    }
    _ = try waitForAddressValue(nil, editing: true)
    try submitFixtureAddress(page)
}

let startupLimit = Date().addingTimeInterval(12)
var running = NSRunningApplication(processIdentifier: pid)
while running == nil && Date() < startupLimit {
    pause(0.2)
    running = NSRunningApplication(processIdentifier: pid)
}
guard let app = running else {
    print("Thor process \(pid) did not reach AppKit")
    exit(1)
}
print("Runner event access=\(CGPreflightPostEventAccess()), screen recording access=\(CGPreflightScreenCaptureAccess())")
_ = app.activate(options: [.activateIgnoringOtherApps])

do {
    _ = try matches("What are you working on", timeout: 25)
    print("PASS AppKit launched the packaged Thor window and CEF rendered the workspace")
} catch {
    print("FAIL packaged launch: \(error)")
    exit(1)
}

var failures = 0
func check(_ label: String, _ body: () throws -> Void) {
    if smokeMode != "full" && !["Address native controls", "Find-in-Page", "New-window-link-isolation"].contains(label) {
        return
    }
    do {
        try body()
        print("PASS \(label)")
    } catch {
        failures += 1
        print("FAIL \(label): \(error)")
        if let visible = try? capture() {
            print("Visible after failure: \(visible.map(\.text).joined(separator: " | "))")
        }
        try? FileManager.default.copyItem(at: screenshot, to: report.appendingPathComponent("\(label).png"))
        try? key(53)
    }
}

check("PR-29-Sites-native-pin-controls") {
    try navigate("alpha", byClick: true)
    try key(17, .maskCommand)
    _ = try matches("What are you working on")
    try navigate("beta")
    try key(40, .maskCommand)
    _ = try waitForControl("Search sites")
    try paste("Fixture Alpha")
    _ = try waitForControl("Pin Fixture Alpha")
    try key(36, .maskAlternate)
    _ = try waitForControl("Unpin Fixture Alpha")
    let search = try waitForControl("Search sites")
    let query: String? = attribute(search, "AXValue")
    guard query == "Fixture Alpha" else { throw SmokeError("Sites search changed after pinning") }
    try clickControl("Unpin Fixture Alpha", visibleText: "Unpin")
    _ = try waitForControl("Pin Fixture Alpha")
    try key(53)
    _ = try matches("Fixture Beta", exact: true)
    try clickControl("Developer toolbox", visibleText: "⌘+⇧+K")
    _ = try waitForControl("Search toolbox")
    try key(53)
    try clickControl("Sites", visibleText: "⌘+K")
    _ = try waitForControl("Search sites")
    try key(53)
}

check("Address native controls") {
    try navigate("alpha")
    let url = "http://127.0.0.1:64791/alpha.html"
    try clickText("Fixture Alpha", exact: true)
    let preview = try waitForControl(defaultAddressName, role: referenceAddress ? "AXTextField" : "AXButton")
    guard addressValue(preview) == url, let bounds = accessibleBounds(preview) else {
        throw SmokeError("Address preview did not expose the current URL and bounds")
    }
    guard let rendered = try capture().first(where: { $0.text.contains(url) && bounds.contains($0.point) }) else {
        throw SmokeError("Could not locate the rendered URL inside the address control")
    }
    let rightInset = bounds.maxX - rendered.bounds.maxX
    print("Address rendering right inset=\(rightInset)pt width=\(bounds.width)pt")
    try FileManager.default.copyItem(at: screenshot, to: report.appendingPathComponent("address-rendering.png"))
    if !referenceAddress && !(rightInset >= -4 && rightInset <= 24) {
        throw SmokeError("The rendered URL did not align with the right edge of the address control")
    }
    guard accessibleControl("Verified HTTPS certificate") == nil else {
        throw SmokeError("Plain HTTP must not show a verified-certificate lock")
    }
    try click(CGPoint(x: bounds.midX, y: bounds.midY))
    let editor = try waitForAddressValue(url, editing: true)
    NSPasteboard.general.clearContents()
    try key(8, .maskCommand)
    let copiedFullAddress = NSPasteboard.general.string(forType: .string) == url
    print("Address first click copied full URL: \(copiedFullAddress)")
    if !referenceAddress && !copiedFullAddress {
        throw SmokeError("First address click did not select the full URL")
    }
    pause(0.65)
    guard let editorBounds = accessibleBounds(editor) else { throw SmokeError("Address editor bounds unavailable") }
    try click(CGPoint(x: editorBounds.minX + 30, y: editorBounds.midY))
    NSPasteboard.general.clearContents()
    try key(8, .maskCommand)
    guard NSPasteboard.general.string(forType: .string)?.isEmpty != false else {
        throw SmokeError("Second address click left selected text")
    }
    try key(7) // x
    guard let edited = addressValue(editor), edited.count == url.count + 1,
          edited.replacingOccurrences(of: "x", with: "") == url else {
        throw SmokeError("Second address click did not leave an insertion caret")
    }
    try key(37, .maskCommand)
    NSPasteboard.general.clearContents()
    try key(8, .maskCommand)
    guard NSPasteboard.general.string(forType: .string) == edited else {
        throw SmokeError("Cmd+L did not select the full address editor text")
    }
    try paste("http://127.0.0.1:64791/beta.html")
    _ = try waitForAddressValue("http://127.0.0.1:64791/beta.html", editing: true)
    try key(36)
    try assertFixtureNavigation("beta")
    try navigate("alpha")
    try navigate("beta")
    guard accessibleControl("Verified HTTPS certificate") == nil else {
        throw SmokeError("Repeated plain HTTP navigation showed a verified-certificate lock")
    }
}

check("PR-36-bookmarks-and-API") {
    try navigate("alpha")
    try toolbox("bookmark current page", "Bookmark current page")
    _ = try waitForControl("Search sites")
    let dataDir = ProcessInfo.processInfo.environment["THOR_DATA_DIR"]!
    let path = "\(dataDir)/bookmarks.json"
    let attributes = try FileManager.default.attributesOfItem(atPath: path)
    guard (attributes[.posixPermissions] as? NSNumber)?.intValue == 0o600 else {
        throw SmokeError("Bookmark permissions are not 0600")
    }
    let data = try Data(contentsOf: URL(fileURLWithPath: path))
    guard let content = String(data: data, encoding: .utf8),
          content.contains("http://127.0.0.1:64791/alpha.html") else {
        throw SmokeError("Saved bookmark file does not contain the fixture page")
    }
    try toolbox("replay request", "API workspace", clickChoice: true, accessibleChoice: "API workspace — Request editor")
    _ = try waitForControl("Request URL")
    try clickControl("Request URL", visibleText: "https://api.example.com/resource")
    try paste("http://127.0.0.1:64791/response.json")
    try key(36, .maskCommand)
    try waitForAccessibleText("200 · ")
    NSPasteboard.general.clearContents()
    try pressControl("Copy body")
    let clipboardDeadline = Date().addingTimeInterval(3)
    while NSPasteboard.general.string(forType: .string) == nil && Date() < clipboardDeadline {
        pause(0.15)
    }
    guard let text = NSPasteboard.general.string(forType: .string),
          let payload = try JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: String],
          payload == ["message": "thor-local-smoke-ok"] else {
        throw SmokeError("Copy body did not return the API fixture response")
    }
}

check("Find-in-Page") {
    func findNeedle() throws {
        let input = try waitForControl("Find in page")
        try clickControl("Find in page", visibleText: "Find in page")
        try paste("needle")
        let query: String? = attribute(input, "AXValue")
        guard query == "needle" else { throw SmokeError("Find field did not accept the search text") }
    }
    func checkCount(_ expected: String) throws {
        if accessibleControl(expected) == nil {
            _ = try matches(expected)
        }
    }
    try navigate("alpha")
    try key(3, .maskCommand)
    try findNeedle()
    try checkCount("1 of 2")
    try key(36)
    try checkCount("2 of 2")
    try key(36, .maskShift)
    try checkCount("1 of 2")
    try key(53)
    guard accessibleControl("Find in page") == nil else { throw SmokeError("Escape left Find visible") }
    try key(3, .maskCommand)
    try findNeedle()
    try checkCount("1 of 2")
    try navigate("beta")
    guard accessibleControl("Find in page") == nil else { throw SmokeError("Navigation kept stale Find controls") }
}

check("New-window-link-isolation") {
    struct BrowserState: Decodable {
        struct Page: Decodable {
            let id: Int
            let identity: Int
            let path: String
        }
        let active_id: Int
        let pages: [Page]
    }
    func readState() throws -> (BrowserState, String) {
        let snapshot = Process()
        let output = Pipe()
        snapshot.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        snapshot.arguments = ["python3", ".github/thor-smoke/bridge.py", "dist/cef/Thor.app/Contents/MacOS/thor-labs", String(pid), "--snapshot"]
        snapshot.standardOutput = output
        try snapshot.run()
        let data = output.fileHandleForReading.readDataToEndOfFile()
        snapshot.waitUntilExit()
        guard snapshot.terminationStatus == 0 else { throw SmokeError("Could not capture the popup page state") }
        return (try JSONDecoder().decode(BrowserState.self, from: data), String(decoding: data, as: UTF8.self))
    }
    func waitForState(_ stage: String, satisfying condition: (BrowserState) -> Bool) throws -> BrowserState {
        let deadline = Date().addingTimeInterval(8)
        var previous = ""
        repeat {
            let (state, snapshot) = try readState()
            if snapshot != previous {
                print("Popup snapshot \(stage): \(snapshot)", terminator: "")
                previous = snapshot
            }
            if condition(state) { return state }
            pause(0.25)
        } while Date() < deadline
        throw SmokeError("Browser state did not reach \(stage)")
    }
    let draft = "Fixture draft survives"
    func checkOpener(_ stage: String) throws {
        _ = try matches("Fixture Opener", exact: true)
        let url = try currentAddress()
        guard url == "http://127.0.0.1:64791/opener.html" else { throw SmokeError("Opener address changed to \(url ?? "missing") \(stage)") }
        let field = try waitForControl("Draft", role: "AXTextArea")
        let value: String? = attribute(field, "AXValue")
        guard value == draft else { throw SmokeError("Opener draft was missing \(stage)") }
    }
    try navigate("opener")
    let initialWindows: [AXUIElement] = attribute(appElement, "AXWindows") ?? []
    try clickControl("Draft", visibleText: "Draft", role: "AXTextArea")
    try paste(draft)
    try checkOpener("before opening the popup")
    let initial = try waitForState("before click") { state in
        state.pages.contains { $0.id == state.active_id && $0.path == "/opener.html" }
    }
    guard let opener = initial.pages.first(where: { $0.id == initial.active_id }) else {
        throw SmokeError("Could not resolve the opener")
    }
    try clickControl("Open separate fixture page", visibleText: "Open separate fixture page")
    let created = try waitForState("popup creation with the opener preserved") { state in
        state.pages.contains { $0.id == opener.id && $0.path == "/opener.html" }
            && state.pages.contains { $0.id != opener.id && $0.identity == opener.identity && $0.path == "/popup.html" }
    }
    guard let popup = created.pages.first(where: { $0.path == "/popup.html" && $0.id != opener.id }) else {
        throw SmokeError("Could not resolve the new popup")
    }
    _ = try waitForState("popup activation") { $0.active_id == popup.id }
    _ = try matches("Popup")
    let popupWindows: [AXUIElement] = attribute(appElement, "AXWindows") ?? []
    guard !initialWindows.isEmpty, popupWindows.count == initialWindows.count else {
        throw SmokeError("The popup changed the native window count")
    }
    let popupURL = try currentAddress()
    guard popupURL == "http://127.0.0.1:64791/popup.html" else { throw SmokeError("The new view does not own the address field") }
    try key(40, .maskCommand)
    _ = try waitForControl("Search sites")
    try paste("Fixture Opener")
    _ = try waitForControl("Fixture Opener — Open page")
    try clickControl("Fixture Opener — Open page", visibleText: "Fixture Opener")
    _ = try waitForState("opener reactivation through Sites") { $0.active_id == opener.id }
    try checkOpener("after switching back")
    try key(40, .maskCommand)
    _ = try waitForControl("Search sites")
    try paste("Fixture Popup")
    _ = try waitForControl("Fixture Popup — Open page")
    guard accessibleControl("Fixture Popup — This tab’s history") == nil else {
        throw SmokeError("The opener history includes the popup")
    }
    try key(36)
    _ = try waitForState("popup reactivation through Sites") { $0.active_id == popup.id }
    _ = try matches("Popup")
    try key(13, .maskCommand)
    _ = try waitForState("popup closure and opener reactivation") { state in
        state.active_id == opener.id && !state.pages.contains { $0.id == popup.id }
    }
    try checkOpener("after closing the popup")
}

check("Rename-and-remove-bookmark") {
    try navigate("alpha")
    try toolbox("bookmark current page", "Bookmark current page")
    _ = try waitForControl("Search sites")
    _ = try waitForControl("Rename bookmark")
    try key(36, .maskAlternate)
    _ = try waitForControl("Bookmark title")
    try replace("Renamed smoke bookmark")
    try key(36)
    _ = try matches("Bookmark renamed")
    let dataDir = ProcessInfo.processInfo.environment["THOR_DATA_DIR"]!
    let store = URL(fileURLWithPath: dataDir).appendingPathComponent("bookmarks.json")
    let readStore = { try String(contentsOf: store, encoding: .utf8) }
    guard try readStore().contains("Renamed smoke bookmark") else { throw SmokeError("Rename was not persisted") }
    try clickControl("Remove bookmark", visibleText: "Remove")
    _ = try matches("Bookmark removed")
    guard !(try readStore().contains("Renamed smoke bookmark")) else { throw SmokeError("Remove was not persisted") }
    try key(53)
    _ = try matches("Fixture Alpha", exact: true)
}

func saveFixture(_ name: String) throws -> Data {
    _ = try matches("Save As")
    let visible = try capture()
    print("Native Save As for \(name): \(visible.map(\.text).joined(separator: " | "))")
    try clickText("Save", exact: true)
    let files = FileManager.default
    let home = files.homeDirectoryForCurrentUser
    let folders = [
        home,
        home.appendingPathComponent("Downloads"),
        home.appendingPathComponent("Documents"),
        home.appendingPathComponent("Desktop"),
        files.temporaryDirectory,
        URL(fileURLWithPath: files.currentDirectoryPath),
    ]
    let deadline = Date().addingTimeInterval(8)
    repeat {
        for folder in folders {
            let path = folder.appendingPathComponent(name)
            if let data = try? Data(contentsOf: path), !data.isEmpty {
                print("Opened the saved fixture at \(path.path)")
                return data
            }
        }
        pause(0.3)
    } while Date() < deadline
    throw SmokeError("The save dialog did not create \(name)")
}

check("API-environment-export") {
    try toolbox("replay request", "API workspace", clickChoice: true, accessibleChoice: "API workspace — Request editor")
    try clickControl("Variables", visibleText: "Variables")
    try clickControl("Run variables (JSON object of strings)", visibleText: "Run variables (JSON object of strings)")
    try replace(#"{"theme":"dark","fixture_token":"disposable-fixture-value"}"#)
    let button = try waitForControl("Export variables (redacted)", role: "AXButton")
    if AXUIElementPerformAction(button, "AXPress" as CFString) != .success {
        try clickText("Export variables (redacted)", exact: true)
    }
    let saved = try saveFixture("thor-environment.json")
    let result = try JSONSerialization.jsonObject(with: saved) as? [String: Any]
    guard let values = result?["values"] as? [[String: Any]],
          values.contains(where: { $0["key"] as? String == "theme" && $0["value"] as? String == "dark" }),
          values.contains(where: { $0["key"] as? String == "fixture_token" && $0["value"] as? String == "" }) else {
        throw SmokeError("The exported environment did not preserve the fixture value and redact the fixture token")
    }
}

check("API-collection-export") {
    try clickControl("New project name", visibleText: "New project name")
    try replace("Smoke project")
    try clickControl("Create", visibleText: "Create")
    _ = try matches("Save your first request here.")
    try clickControl("Request URL", visibleText: "https://api.example.com/resource")
    try replace("http://127.0.0.1:64791/response.json")
    try clickControl("Request name", visibleText: "Request name")
    try replace("Fixture JSON")
    try clickControl("Save request", visibleText: "Save request")
    _ = try matches("Saved to project")
    try clickControl("Export saved requests", visibleText: "Export saved requests")
    let saved = try saveFixture("thor-collection.json")
    let result = try JSONSerialization.jsonObject(with: saved) as? [String: Any]
    guard let items = result?["item"] as? [[String: Any]], items.first?["name"] as? String == "Fixture JSON" else {
        throw SmokeError("The exported collection was incorrect")
    }
}

check("Website-download") {
    try navigate("alpha")
    try clickControl("Download website fixture", visibleText: "Download website fixture")
    let saved = try saveFixture("thor-site-fixture.json")
    let result = try JSONSerialization.jsonObject(with: saved) as? [String: String]
    guard result?["message"] == "thor-local-smoke-ok" else { throw SmokeError("The downloaded site JSON was incorrect") }
}


check("Control Center search") {
    func setSearch(_ text: String) throws {
        let field = try waitForControl("Find a feature")
        guard let bounds = accessibleBounds(field) else {
            throw SmokeError("Feature search has no accessible bounds")
        }
        try click(CGPoint(x: bounds.midX, y: bounds.midY))
        if text.isEmpty {
            try key(0, .maskCommand)
            try key(51)
        } else {
            try replace(text)
        }
        let actual: String? = attribute(field, "AXValue")
        guard actual == text else { throw SmokeError("Feature search value was '\(actual ?? "missing")'") }
    }

    try toolbox("developer control center", "Developer Control Center")
    _ = try waitForControl("Component Tree Lens", prefix: true)
    try setSearch("performance-sla")
    try pressControl("Performance SLA", prefix: true)
    try waitForHeading("Performance SLA")
    try setSearch("no matching fixture")
    try waitForAccessibleText("No features match")
    try waitForHeading("Performance SLA")
    try setSearch("")
    _ = try waitForControl("Component Tree Lens", prefix: true)
}

check("AI request inspector") {
    try toolbox(
        "inspect an ai request", "Inspect an AI request", clickChoice: true,
        accessibleChoice: "Inspect an AI request — Pasted request JSON"
    )
    try clickControl("Request body (JSON)", visibleText: "Request body (JSON)", offsetY: 35)
    try replace(#"{"model":"smoke-model","prompt":"Local smoke fixture"}"#)
    try clickControl("Inspect request", visibleText: "Inspect request", role: "AXButton")
    _ = try matches("Summary ready", exact: true)
    _ = try waitForControl("Copy summary", role: "AXButton")
}

check("Ethereum call inspector") {
    let fixture = try String(contentsOfFile: "tests/fixtures/web3_balance_call.json", encoding: .utf8)
    try toolbox("inspect an ethereum call", "Inspect an Ethereum call")
    try clickControl("Call request (JSON)", visibleText: "Call request (JSON)", offsetY: 35)
    try replace(fixture)
    try clickControl("Inspect call", visibleText: "Inspect call", role: "AXButton")
    try waitForAccessibleText("Call decoded")
    try waitForAccessibleText(#""signature": "balanceOf(address)""#)
}

try? key(12, .maskCommand)
exit(failures == 0 ? 0 : 1)
