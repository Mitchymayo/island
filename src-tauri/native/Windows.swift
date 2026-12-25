// Snaps windows into place: from the panel, with shortcuts and by dragging. This was the District
// app; Layout, Screens, WindowMover, DragSnap, HotKeys, Similar and WindowGroups came from there.
// It also tells when an app fills a screen.
import AppKit
import Carbon.HIToolbox

final class Windows {
    static let shared = Windows()
    private static let district = "com.mitchell.district"
    /// The app in front before Island: a click on the panel brings Island to the front.
    private var last: pid_t = 0
    private var wantsKeys = false, wantsDrag = false, wantsRestore = false
    private var keysOn = false
    private var watch: NSKeyValueObservation?
    private var groups: [WindowGroups.Group] = []

    /// Control and Option with a key, the same as Rectangle. The last two need Command as well.
    private static let keys: [(Action, Int, Bool)] = [
        (.leftHalf, kVK_LeftArrow, false), (.rightHalf, kVK_RightArrow, false), (.topHalf, kVK_UpArrow, false), (.bottomHalf, kVK_DownArrow, false),
        (.topLeft, kVK_ANSI_U, false), (.topRight, kVK_ANSI_I, false), (.bottomLeft, kVK_ANSI_J, false), (.bottomRight, kVK_ANSI_K, false),
        (.firstThird, kVK_ANSI_D, false), (.centerThird, kVK_ANSI_F, false), (.lastThird, kVK_ANSI_G, false),
        (.firstTwoThirds, kVK_ANSI_E, false), (.lastTwoThirds, kVK_ANSI_T, false),
        (.maximize, kVK_Return, false), (.center, kVK_ANSI_C, false), (.restore, kVK_Delete, false),
        (.nextDisplay, kVK_RightArrow, true), (.prevDisplay, kVK_LeftArrow, true),
    ]

    func start() {
        let me = ProcessInfo.processInfo.processIdentifier
        if let front = NSWorkspace.shared.frontmostApplication?.processIdentifier, front != me { last = front }
        let center = NSWorkspace.shared.notificationCenter
        center.addObserver(forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main) { [weak self] n in
            guard let app = n.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication, app.processIdentifier != me else { return }
            self?.last = app.processIdentifier
        }
        // District opened or quit: only one of the two may listen, or every window moves twice. macOS
        // sends no launch message for a menu bar app, so this follows the list of running apps.
        watch = NSWorkspace.shared.observe(\.runningApplications) { [weak self] _, _ in DispatchQueue.main.async { self?.apply() } }
    }

    /// Turns the shortcuts and dragging on or off. `ask` is for a switch the user just turned on.
    func enable(keys: Bool, drag: Bool, restore: Bool, ask: Bool) throws {
        if ask { try allowed() }
        (wantsKeys, wantsDrag, wantsRestore) = (keys, drag, restore)
        apply()
    }

    private func apply() {
        guard wantsKeys || wantsDrag || wantsRestore || keysOn || DragSnapper.shared.isEnabled || DragSnapper.shared.restoresSize else { return }
        let districtRuns = !NSRunningApplication.runningApplications(withBundleIdentifier: Self.district).isEmpty
        DragSnapper.shared.set(snaps: wantsDrag && !districtRuns, restores: wantsRestore && !districtRuns)
        let on = wantsKeys && !districtRuns
        guard on != keysOn else { return }
        keysOn = on
        guard on else { return HotKeys.removeAll() }
        var taken = 0
        for (action, key, command) in Self.keys {
            let with = UInt32(controlKey | optionKey | (command ? cmdKey : 0))
            if !HotKeys.register(keyCode: UInt32(key), modifiers: with, handler: { [weak self] in
                do { try self?.snap(action.rawValue) } catch let e as Fail { send("snap.note", ["text": e.text]) } catch {}
            }) { taken += 1 }
        }
        if taken > 0 { send("snap.note", ["text": "\(taken) window shortcuts are taken by another app"]) }
    }

    private func allowed() throws {
        guard !WindowMover.isTrusted else { return }
        WindowMover.requestTrust()
        // An entry left by an older build looks switched on but no longer counts, and macOS then asks
        // nothing. So show the list, and say what to do in both cases.
        if let list = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility") { NSWorkspace.shared.open(list) }
        throw Fail("Turn on Island in this list. Already on? Remove it with − first.")
    }

    func snap(_ name: String) throws {
        guard let action = Action(rawValue: name) else { throw Fail("Unknown place.") }
        try allowed()
        guard last > 0, NSRunningApplication(processIdentifier: last) != nil else { throw Fail("Click a window first, then come back here.") }
        guard WindowMover.perform(action, in: last) else { throw Fail(action == .restore ? "That window has nothing to go back to." : "That window cannot be moved there.") }
    }

    /// Windows that look like they belong together. Asking for them never brings up a permission question.
    func suggested() -> [String: Any] {
        groups = WindowMover.isTrusted ? WindowGroups.suggested() : []
        return ["groups": groups.map { ["title": $0.title, "count": $0.windows.count] }, "back": WindowGroups.canPutBack]
    }
    func arrange(_ index: Int, title: String) throws {
        try allowed()
        guard groups.indices.contains(index), groups[index].title == title else { throw Fail("Those windows have changed. Open this again.") }
        WindowGroups.arrange(groups[index])
    }

    /// True while a window covers a whole screen, like a full-screen video. Top left is 0, 0.
    static func covered(x: Double, y: Double, w: Double, h: Double) -> Bool {
        let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
        return list.contains { one in
            guard (one[kCGWindowLayer as String] as? Int) == 0, let b = one[kCGWindowBounds as String] as? NSDictionary, let r = CGRect(dictionaryRepresentation: b) else { return false }
            return abs(r.minX - x) < 1 && abs(r.minY - y) < 1 && r.width >= w - 1 && r.height >= h - 1
        }
    }
}
