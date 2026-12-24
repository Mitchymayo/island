// Notifications from other apps, shown under the notch. macOS has no way to ask for another
// app's notifications, so Island reads the banner's words through Accessibility, slides the
// banner off the screen, and presses it when the line is clicked. Nothing is stored.
import AppKit
import ApplicationServices

private func attr(_ e: AXUIElement, _ name: String) -> CFTypeRef? {
    var v: CFTypeRef?
    return AXUIElementCopyAttributeValue(e, name as CFString, &v) == .success ? v : nil
}

/// Asks for Accessibility, with the macOS question if it was never answered.
func accessibilityAllowed() -> Bool {
    AXIsProcessTrustedWithOptions([kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary)
}

final class Notices {
    static let shared = Notices()
    private var observer: AXObserver?
    private var pid: pid_t = 0
    private var timer: Timer?
    private var banners: [Int: AXUIElement] = [:]
    private var known: [AXUIElement] = []
    private var home: CGPoint?
    private var leaving: NSObjectProtocol?
    private var nextId = 1
    private static let center = "com.apple.notificationcenterui"

    func enable(_ on: Bool) throws -> Bool {
        timer?.invalidate()
        timer = nil
        if let observer { CFRunLoopRemoveSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(observer), .commonModes) }
        observer = nil
        pid = 0
        guard on else { putBack(); return true }
        guard accessibilityAllowed() else { throw Fail("Allow Island under Privacy & Security, Accessibility, then turn this on again.") }
        attach()
        // Notification Center can restart; look for it again now and then.
        timer = Timer.scheduledTimer(withTimeInterval: 10, repeats: true) { [weak self] _ in self?.attach() }
        return true
    }

    private func attach() {
        guard let app = NSRunningApplication.runningApplications(withBundleIdentifier: Self.center).first, app.processIdentifier != pid else { return }
        pid = app.processIdentifier
        rescue()
        if leaving == nil {
            leaving = NotificationCenter.default.addObserver(forName: NSApplication.willTerminateNotification, object: nil, queue: .main) { [weak self] _ in self?.putBack() }
        }
        var made: AXObserver?
        guard AXObserverCreate(pid, { _, _, _, _ in Notices.shared.look() }, &made) == .success, let made else { return }
        observer = made
        let e = AXUIElementCreateApplication(pid)
        for n in [kAXWindowCreatedNotification, kAXCreatedNotification, kAXLayoutChangedNotification] { AXObserverAddNotification(made, e, n as CFString, nil) }
        CFRunLoopAddSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(made), .commonModes)
    }

    private func windows() -> [AXUIElement] { attr(AXUIElementCreateApplication(pid), kAXWindowsAttribute) as? [AXUIElement] ?? [] }

    private func find(_ e: AXUIElement, _ depth: Int = 0) -> [(AXUIElement, Bool)] {
        guard depth < 12 else { return [] }
        let sub = attr(e, kAXSubroleAttribute) as? String ?? ""
        if sub == "AXNotificationCenterBanner" { return [(e, false)] }
        // An alert (a call, a reminder with buttons) keeps macOS's own window, so its buttons stay there.
        if sub == "AXNotificationCenterAlert" { return [(e, true)] }
        return (attr(e, kAXChildrenAttribute) as? [AXUIElement] ?? []).flatMap { find($0, depth + 1) }
    }

    private func words(_ e: AXUIElement, _ depth: Int = 0) -> [String] {
        guard depth < 8 else { return [] }
        var out: [String] = []
        if attr(e, kAXRoleAttribute) as? String == kAXStaticTextRole, let s = attr(e, kAXValueAttribute) as? String, !s.isEmpty { out.append(s) }
        return out + (attr(e, kAXChildrenAttribute) as? [AXUIElement] ?? []).flatMap { words($0, depth + 1) }
    }

    func look() {
        for w in windows() {
            let all = find(w)
            known.removeAll { k in !all.contains { CFEqual($0.0, k) } }
            guard !all.isEmpty else { continue }
            for (b, alert) in all where !alert && !known.contains(where: { CFEqual($0, b) }) {
                let parts = words(b)
                guard !parts.isEmpty else { continue }
                known.append(b)
                // The banner's description starts with the name of the app.
                let app = (attr(b, kAXDescriptionAttribute) as? String)?.components(separatedBy: ", ").first ?? ""
                let id = nextId
                nextId += 1
                banners[id] = b
                banners[id - 20] = nil
                send("notice", ["id": id, "app": app, "title": parts[0], "body": parts.dropFirst().joined(separator: " ")])
            }
            if all.contains(where: \.1) { putBack() } else { moveAway(w) }
        }
    }

    /// The banner still reaches Notification Center; it is only moved out of sight.
    private func moveAway(_ w: AXUIElement) {
        guard let raw = attr(w, kAXPositionAttribute) else { return }
        var at = CGPoint.zero
        AXValueGetValue(raw as! AXValue, .cgPoint, &at)
        guard at.x > -5000 else { return }
        home = at
        var away = CGPoint(x: -9000, y: at.y)
        if let v = AXValueCreate(.cgPoint, &away) { AXUIElementSetAttributeValue(w, kAXPositionAttribute as CFString, v) }
        settle()
    }
    /// Back in place once the banner is gone, so opening Notification Center looks right.
    private func settle() {
        DispatchQueue.main.asyncAfter(deadline: .now() + 6) { [weak self] in
            guard let self, self.home != nil else { return }
            if self.windows().allSatisfy({ self.find($0).isEmpty }) { self.putBack() } else { self.look(); self.settle() }
        }
    }
    /// If Island was stopped while a banner was away, the window is still out there.
    private func rescue() {
        for w in windows() {
            var at = CGPoint.zero
            guard home == nil, let raw = attr(w, kAXPositionAttribute) else { continue }
            AXValueGetValue(raw as! AXValue, .cgPoint, &at)
            if at.x < -5000 { home = CGPoint(x: 0, y: at.y); putBack() }
        }
    }
    private func putBack() {
        guard var at = home, let v = AXValueCreate(.cgPoint, &at) else { return }
        for w in windows() { AXUIElementSetAttributeValue(w, kAXPositionAttribute as CFString, v) }
        home = nil
    }

    func open(_ id: Int) {
        guard let b = banners.removeValue(forKey: id) else { return }
        putBack()
        AXUIElementPerformAction(b, kAXPressAction as CFString)
    }
}
