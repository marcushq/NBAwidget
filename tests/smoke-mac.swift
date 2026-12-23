// Drives the built program with real mouse and keyboard input and checks the result.
// It changes the user's settings and login item, so it only runs on CI.
import AppKit
import ApplicationServices

guard ProcessInfo.processInfo.environment["CI"] != nil else { fatalError("This changes user settings; it is meant for CI only.") }
let home = FileManager.default.homeDirectoryForCurrentUser.path
let settingsFile = home + "/Library/Application Support/NbaWidget/settings.json"
let agent = home + "/Library/LaunchAgents/io.github.nbawidget.plist"
var app = Process()
app.executableURL = URL(fileURLWithPath: "target/mac/NBA Widget.app/Contents/MacOS/NbaWidget")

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
key(48, .maskControl)
pause(2)
clickPanel(99, 228) // Los Angeles Lakers
waitFor("following a team is saved") { (settings()["FavoriteTeams"] as? [String]) == ["LAL"] }
let long = itemPlace().width
clickPanel(180, 384)
waitFor("the item can be made shorter") { settings()["Compact"] as? Bool == true && itemPlace().width < long }
clickPanel(180, 428)
waitFor("the login item is written") { (try? String(contentsOfFile: agent, encoding: .utf8))?.contains("NbaWidget</string>") == true }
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
memory("on Retina")
clickPanel(356, 24) // hits the gear only if the coordinates are right
clickPanel(99, 228)
waitFor("clicks hit the right place on Retina") { (settings()["FavoriteTeams"] as? [String]) == [] }
if !app.isRunning { fail("the program still runs") }
app.terminate()
say("DONE")
