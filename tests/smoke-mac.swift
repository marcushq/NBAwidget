// Drives the built program with real mouse and keyboard input and checks the result.
// It changes the user's settings and login item, so it only runs on CI.
import AppKit
import ApplicationServices

guard ProcessInfo.processInfo.environment["CI"] != nil else { fatalError("This changes user settings; it is meant for CI only.") }
let home = FileManager.default.homeDirectoryForCurrentUser.path
// The edition to test: NbaWidget, or BallTaskbar without logos.
let id = ProcessInfo.processInfo.environment["APP_ID"] ?? "NbaWidget"
let name = id == "BallTaskbar" ? "BallTaskbar" : "NBA Widget"
let settingsFile = home + "/Library/Application Support/\(id)/settings.json"
let agent = home + "/Library/LaunchAgents/io.github.\(id.lowercased()).plist"
var app = Process()
app.executableURL = URL(fileURLWithPath: "target/mac/\(name).app/Contents/MacOS/\(id)")

@discardableResult func run(_ path: String, _ arguments: [String]) -> String {
    let process = Process(), pipe = Pipe()
    process.executableURL = URL(fileURLWithPath: path)
    process.arguments = arguments
    process.standardOutput = pipe
    try! process.run()
    let output = pipe.fileHandleForReading.readDataToEndOfFile()
    process.waitUntilExit()
    return String(decoding: output, as: UTF8.self)
}
func say(_ text: String) { print(text); fflush(stdout) }
func pause(_ seconds: Double) { Thread.sleep(forTimeInterval: seconds) }
// Screenshots go to the log as base64, readable even when artifact uploads fail.
func shot(_ name: String) {
    let file = "/tmp/\(name).jpg"
    run("/usr/sbin/screencapture", ["-x", "-t", "jpg", file])
    if let data = FileManager.default.contents(atPath: file) { say("SHOT:\(name):\(data.base64EncodedString())") }
}
func fail(_ what: String) -> Never { shot("failure"); say("FAILED: \(what)"); app.terminate(); exit(1) }
func waitFor(_ what: String, _ condition: () -> Bool) {
    for _ in 1...50 { if condition() { say("OK: \(what)"); return }; pause(0.2) }
    fail(what)
}
func attribute(_ element: AXUIElement, _ name: String) -> AnyObject? {
    var value: AnyObject?
    AXUIElementCopyAttributeValue(element, name as CFString, &value)
    return value
}
func program() -> AXUIElement { AXUIElementCreateApplication(app.processIdentifier) }
func item() -> AXUIElement? {
    guard let bar = attribute(program(), "AXExtrasMenuBar") else { return nil }
    return (attribute(bar as! AXUIElement, "AXChildren") as? [AXUIElement])?.first
}
func itemPlace() -> CGRect {
    var point = CGPoint.zero, size = CGSize.zero
    guard let item = item(), let p = attribute(item, "AXPosition"), let s = attribute(item, "AXSize") else { return .zero }
    AXValueGetValue(p as! AXValue, .cgPoint, &point)
    AXValueGetValue(s as! AXValue, .cgSize, &size)
    return CGRect(origin: point, size: size)
}
func itemTitle() -> String { item().flatMap { attribute($0, "AXTitle") as? String } ?? "" }
func panel() -> CGRect? {
    let windows = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as! [[String: Any]]
    return windows.filter { $0["kCGWindowOwnerPID"] as? Int32 == app.processIdentifier }
        .compactMap { CGRect(dictionaryRepresentation: $0["kCGWindowBounds"] as! CFDictionary) }.first { $0.height > 300 }
        // Glass has room for its shadow around it.
        .map { $0.width > 400 ? CGRect(x: $0.minX + 32, y: $0.minY + 8, width: $0.width - 64, height: $0.height - 40) : $0 }
}
func mouse(_ type: CGEventType, _ at: CGPoint, _ button: CGMouseButton = .left) {
    CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: at, mouseButton: button)!.post(tap: .cghidEventTap)
    pause(0.1)
}
func click(_ at: CGPoint, right: Bool = false) {
    mouse(.mouseMoved, at)
    mouse(right ? .rightMouseDown : .leftMouseDown, at, right ? .right : .left)
    mouse(right ? .rightMouseUp : .leftMouseUp, at, right ? .right : .left)
}
/// By distance from the left and top edges of the panel.
func clickPanel(_ x: Double, _ y: Double) {
    guard let panel = panel() else { fail("the panel is open") }
    click(CGPoint(x: panel.minX + x, y: panel.minY + y))
    pause(0.5)
}
func key(_ code: CGKeyCode, _ flags: CGEventFlags = []) {
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)!
        event.flags = flags
        event.post(tap: .cghidEventTap)
        pause(0.05)
    }
    pause(0.4)
}
func settings() -> [String: Any] {
    let data = FileManager.default.contents(atPath: settingsFile) ?? Data()
    return (try? JSONSerialization.jsonObject(with: data) as? [String: Any]) ?? [:]
}
func memory(_ what: String) {
    let output = run("/usr/bin/footprint", [String(app.processIdentifier)])
    let line = output.split(separator: "\n").first { $0.contains("Footprint:") } ?? "unknown"
    let cpu = run("/bin/ps", ["-o", "rss=,time=", "-p", String(app.processIdentifier)])
    say("MEMORY \(what): \(line) | rss and CPU \(cpu)")
}

func scroll(_ points: Int32) {
    CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: points, wheel2: 0, wheel3: 0)!.post(tap: .cghidEventTap)
}
/// The pixels of the panel as shown right now.
func picture(_ part: CGRect? = nil) -> [UInt8] {
    let r = part ?? panel()!, file = "/tmp/part.png"
    run("/usr/sbin/screencapture", ["-x", "-R", "\(r.minX),\(r.minY),\(r.width),\(r.height)", file])
    let image = NSBitmapImageRep(data: FileManager.default.contents(atPath: file)!)!
    return Array(UnsafeBufferPointer(start: image.bitmapData!, count: image.bytesPerRow * image.pixelsHigh))
}
/// How many of 1000 bytes clearly differ.
func difference(_ a: [UInt8], _ b: [UInt8]) -> Int {
    a.count != b.count ? 1000 : zip(a, b).filter { abs(Int($0) - Int($1)) > 16 }.count * 1000 / a.count
}
/// While scrolling, the screen must show one picture at a time and not a blend of several.
func checkScrolling(_ what: String) {
    mouse(.mouseMoved, CGPoint(x: panel()!.minX + 250, y: panel()!.minY + 24))
    pause(1)
    let top = picture()
    scroll(-40)
    pause(1)
    let lower = picture()
    if difference(top, lower) < 10 { fail("the page scrolls") }
    scroll(40)
    pause(1)
    func seconds() -> Double { // of CPU time
        let parts = run("/bin/ps", ["-o", "time=", "-p", String(app.processIdentifier)]).split(separator: ":")
        return Double(parts[0].trimmingCharacters(in: .whitespaces))! * 60 + Double(parts[1].trimmingCharacters(in: .whitespacesAndNewlines))!
    }
    let before = seconds(), done = DispatchSemaphore(value: 0)
    DispatchQueue.global().async {
        for index in 1...240 { scroll(index % 2 == 1 ? -40 : 40); Thread.sleep(forTimeInterval: 0.016) }
        done.signal()
    }
    pause(0.3)
    var blends: [Int] = []
    for _ in 1...6 { let now = picture(); blends.append(min(difference(now, top), difference(now, lower))) }
    done.wait()
    pause(0.5)
    say("MEMORY scrolling \(what): blended \(blends) of 1000, \((seconds() - before) / 240 * 1000) ms of CPU per step")
    if blends.max()! > 2 { fail("scrolling is sharp \(what)") }
    say("OK: scrolling is sharp \(what)")
}

/// Shows a picture behind everything: white, or stripes in strong colors.
func wallpaper(_ name: String, _ colors: [NSColor]) {
    let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 1024, pixelsHigh: 768, bitsPerSample: 8, samplesPerPixel: 4,
        hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: image)
    for index in 0..<16 {
        colors[index % colors.count].setFill()
        NSRect(x: index * 64, y: 0, width: 64, height: 768).fill()
    }
    let url = URL(fileURLWithPath: "/tmp/\(name).png")
    try! image.representation(using: .png, properties: [:])!.write(to: url)
    try! NSWorkspace.shared.setDesktopImageURL(url, for: NSScreen.main!)
    pause(2)
}

say("Accessibility allowed: \(AXIsProcessTrusted()), \(ProcessInfo.processInfo.operatingSystemVersionString)")
try! app.run()
waitFor("the item appears with a score or message") { itemTitle().count > 5 && itemPlace().width > 20 }
pause(5)
say("Item: \(itemTitle()) at \(itemPlace())")
memory("idle")
let place = CGPoint(x: itemPlace().midX, y: itemPlace().midY)
click(place)
waitFor("a click opens the panel") { panel() != nil }
let first = panel()!
say("Panel: \(first)")
if first.minY < itemPlace().maxY - 2 { fail("the panel covers the menu bar") }
pause(3)
shot("games")
clickPanel(60, 96)
pause(0.5)
shot("details")
clickPanel(148, 212)
pause(3)
shot("teamstats")
key(48, .maskControl)
pause(3)
shot("standings")
checkScrolling("in the standings")
key(48, .maskControl)
pause(2)
clickPanel(99, 228) // Los Angeles Lakers
waitFor("following a team is saved") { (settings()["FavoriteTeams"] as? [String]) == ["LAL"] }
let long = itemPlace().width
clickPanel(180, 384)
waitFor("the item can be made shorter") { settings()["Compact"] as? Bool == true && itemPlace().width < long }
clickPanel(180, 428)
waitFor("the login item is written") { (try? String(contentsOfFile: agent, encoding: .utf8))?.contains("\(id)</string>") == true }
if !run("/usr/bin/plutil", ["-lint", agent]).contains("OK") { fail("the login item is valid") }
pause(1)
shot("settings")
clickPanel(180, 428)
waitFor("the login item is removed") { !FileManager.default.fileExists(atPath: agent) }
clickPanel(180, 384)
if panel() != first { fail("the panel keeps its place and size") }
clickPanel(44, 536)
key(48)
key(48)
shot("focus")
key(53)
waitFor("escape closes the panel") { panel() == nil }
pause(0.5)
click(place)
waitFor("the panel opens again") { panel() != nil }
click(place)
waitFor("a second click closes it") { panel() == nil }
pause(0.5)
click(place)
waitFor("the panel opens a third time") { panel() != nil }
click(CGPoint(x: 300, y: 600))
waitFor("a click elsewhere closes it") { panel() == nil }
DispatchQueue.global().async { pause(1.5); shot("menu"); key(53) }
click(place, right: true)
pause(3)
memory("after using everything")

if !app.isRunning { fail("the program still runs") }
app.terminate()
app.waitUntilExit()

// The CI's Macs have see-through things turned off, so everything up to here had the black background.
run("/usr/bin/defaults", ["write", "com.apple.universalaccess", "reduceTransparency", "-bool", "false"])
run("/usr/bin/killall", ["universalaccessd", "SystemUIServer", "ControlCenter", "Dock"])
pause(5)
say("Item: transparency reduced: \(run("/usr/bin/defaults", ["read", "com.apple.universalaccess", "reduceTransparency"])), "
    + "seen by programs: \(NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency)")

// A live game, drawn as on a Retina screen, which the CI does not have. The debug build takes its scores from a file.
try! "{\"FavoriteTeams\":[\"LAL\"]}".write(toFile: settingsFile, atomically: true, encoding: .utf8)
app = Process()
app.executableURL = URL(fileURLWithPath: "target/debug/NbaWidget")
app.environment = ProcessInfo.processInfo.environment.merging(
    ["NBAWIDGET_SCALE": "2", "NBAWIDGET_SCORES": "tests/fixtures/espn-scoreboard.json"]) { $1 }
try! app.run()
waitFor("the live game of the followed team is shown") { itemTitle().hasPrefix("IND 29 – 37 LAL") }
say("Item: \(itemTitle())")
pause(2)
click(CGPoint(x: itemPlace().midX, y: itemPlace().midY))
waitFor("the panel has the same size on Retina") { panel()?.size == first.size }
pause(3)
shot("live")
mouse(.mouseMoved, CGPoint(x: panel()!.minX + 250, y: panel()!.minY + 24))
wallpaper("white", [.white])
let corner = panel()!
let inside = picture(CGRect(x: corner.minX + 1, y: corner.maxY - 2, width: 1, height: 1))[0]
let outside = picture(CGRect(x: corner.minX - 2, y: corner.maxY + 1, width: 1, height: 1))[0]
say("Item: beside the round corner \(inside), farther out \(outside)")
if abs(Int(inside) - Int(outside)) > 8 { fail("the corners have no square edge") }
shot("white")
wallpaper("colors", [.systemRed, .systemYellow, .systemGreen, .systemBlue, .systemPurple, .white])
shot("colors")
memory("on Retina")
key(48, .maskControl)
pause(3)
checkScrolling("on Retina")
clickPanel(356, 24) // hits the gear only if the coordinates are right
clickPanel(99, 228)
waitFor("clicks hit the right place on Retina") { (settings()["FavoriteTeams"] as? [String]) == [] }
click(CGPoint(x: panel()!.minX - 10, y: panel()!.midY))
waitFor("a click right beside the glass closes it") { panel() == nil }
if !app.isRunning { fail("the program still runs") }
app.terminate()
if id == "BallTaskbar" && FileManager.default.fileExists(atPath: home + "/Library/Caches/BallTaskbar/logos") { fail("no logos are downloaded") }
say("DONE")
