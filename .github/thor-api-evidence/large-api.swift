func apiDigest(_ data: Data) -> String {
    SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
}

func apiClipboard(_ label: String, where predicate: (String) -> Bool) throws -> String {
    let deadline = Date().addingTimeInterval(8)
    repeat {
        if let text = NSPasteboard.general.string(forType: .string), predicate(text) {
            return text
        }
        pause(0.2)
    } while Date() < deadline
    let bytes = NSPasteboard.general.string(forType: .string)?.utf8.count ?? 0
    throw SmokeError("\(label) did not match the fixture (clipboard has \(bytes) bytes)")
}

func saveAPICapture(_ name: String) throws {
    try requireThorForeground(for: "API screen capture")
    try FileManager.default.copyItem(at: screenshot, to: report.appendingPathComponent(name + ".png"))
}

func firstFixtureWord() throws -> CGPoint {
    let phrase = "Fixture product 00000"
    _ = try matches(phrase)
    let request = VNRecognizeTextRequest()
    request.recognitionLevel = .accurate
    request.usesLanguageCorrection = false
    try VNImageRequestHandler(url: screenshot, options: [:]).perform([request])
    let display = CGDisplayBounds(CGMainDisplayID())
    for observation in request.results ?? [] {
        guard let candidate = observation.topCandidates(1).first,
              let phraseRange = candidate.string.range(of: phrase),
              let token = candidate.string.range(of: "Fixture", range: phraseRange),
              let box = try candidate.boundingBox(for: token) else { continue }
        return CGPoint(
            x: display.minX + box.boundingBox.midX * display.width,
            y: display.minY + (1 - box.boundingBox.midY) * display.height
        )
    }
    throw SmokeError("Could not locate the first response word in the native capture")
}

func apiDoubleClick(_ point: CGPoint) throws {
    try requireThorForeground(for: "API text selection")
    for count in [Int64(1), Int64(2)] {
        for kind: CGEventType in [.leftMouseDown, .leftMouseUp] {
            guard let event = CGEvent(mouseEventSource: nil, mouseType: kind,
                                      mouseCursorPosition: point, mouseButton: .left) else {
                throw SmokeError("Could not create the API selection event")
            }
            event.setIntegerValueField(.mouseEventClickState, value: count)
            event.flags = []
            event.post(tap: .cghidEventTap)
            pause(0.04)
        }
    }
    pause(0.2)
}

check("API-large-response-native") {
    guard let temp = ProcessInfo.processInfo.environment["RUNNER_TEMP"] else {
        throw SmokeError("RUNNER_TEMP is missing")
    }
    let fixture = URL(fileURLWithPath: temp).appendingPathComponent("inventory-formatted.json")
    let expected = try String(contentsOf: fixture, encoding: .utf8)
    let rawDigest = "d7d4f4227b1d7265ef96a4578fc35e49c5fa2a25c99388d5b8a7c95f215f3289"
    let formattedDigest = "5233efa0ebc92e7bd1de4bd65e833f5f6a216ff9b96610d11a0324af8b1ad2b8"
    guard expected.utf8.count == 1_009_236, apiDigest(Data(expected.utf8)) == formattedDigest else {
        throw SmokeError("Invalid formatted fixture")
    }

    try toolbox("replay request", "API workspace", clickChoice: true, accessibleChoice: "API workspace — Request editor")
    try clickControl("New request", visibleText: "New request", role: "AXButton")
    try clickControl("Checks", visibleText: "Checks")
    try clickControl("Response checks (JSON)", visibleText: "Response checks (JSON)", offsetY: 35)
    try replace(#"{"status":200,"headers":{"content-type":"application/json"},"json":{"ok":true}}"#)
    try clickControl("Request URL", visibleText: "https://api.example.com/resource")
    try replace("http://127.0.0.1:64791/inventory.json")
    try key(36, .maskCommand)
    try waitForAccessibleText("3/3 response checks passed.")

    NSPasteboard.general.clearContents()
    try clickText("Copy body", exact: true)
    let raw = try apiClipboard("Copy body") { $0.utf8.count == 604_224 }
    guard apiDigest(Data(raw.utf8)) == rawDigest else {
        throw SmokeError("Copy body returned a different raw SHA-256")
    }
    print("Native Copy body SHA-256 \(rawDigest), \(raw.utf8.count) bytes")

    // Page down from the Copy button to bring the outer document's response pane into view.
    try key(121)
    let firstWord = try firstFixtureWord()
    try saveAPICapture("large-api-top")
    try apiDoubleClick(firstWord)
    NSPasteboard.general.clearContents()
    try key(8, .maskCommand)
    _ = try apiClipboard("Native selected word") { $0 == "Fixture" }
    try click(firstWord)

    try key(121)
    let deadline = Date().addingTimeInterval(8)
    var moved = false
    repeat {
        let lines = try capture().map { normalized($0.text) }
        moved = lines.contains { $0.contains("fixture product ") }
            && !lines.contains { $0.contains("fixture product 00000") }
        if !moved { pause(0.3) }
    } while !moved && Date() < deadline
    guard moved else { throw SmokeError("Page Down did not advance the focused response pane") }
    try key(116)
    _ = try matches("Fixture product 00000")

    // Select All may include other workbench text. Require the complete formatted response within it.
    try clickText("Fixture product 00000")
    try key(0, .maskCommand)
    NSPasteboard.general.clearContents()
    try key(8, .maskCommand)
    let selected = try apiClipboard("Native Select All and Copy") { $0.utf8.count >= expected.utf8.count }
    guard let body = selected.range(of: expected, options: .literal),
          apiDigest(Data(selected[body].utf8)) == formattedDigest else {
        throw SmokeError("Native selection did not contain the exact formatted JSON")
    }
    print("Native selection SHA-256 \(formattedDigest), \(expected.utf8.count) bytes")

    try key(3, .maskCommand)
    _ = try waitForControl("Find in page")
    try clickControl("Find in page", visibleText: "Find in page")
    try replace("Fixture product 02999")
    if accessibleControl("1 of 1") == nil { _ = try matches("1 of 1") }
    _ = try matches("Fixture product 02999")
    try saveAPICapture("large-api-find-tail")
    try key(53)
    guard accessibleControl("Find in page") == nil else {
        throw SmokeError("Escape did not close native Find")
    }

    print("Native API evidence records correctness and screen captures only.")
}
