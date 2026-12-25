import AppKit
import ApplicationServices

/// Reads and moves windows through the macOS Accessibility API.
/// The size/position/size order and the AXEnhancedUserInterface toggle follow the
/// approach used by Rectangle (MIT, see LICENSE-THIRD-PARTY.md).
enum WindowMover {
    private struct Saved {
        let window: AXUIElement
        let original: CGRect   // frame before Island first touched it (AppKit coords)
        var lastSet: CGRect    // frame the window ended up with after Island's last move
        var snapped: Bool      // it sits in a zone, so dragging it away brings the old size back
    }

    private static var history: [Saved] = []
    private static let historyLimit = 50
    /// A hung app must not freeze Island for the default several seconds per call.
    private static let messagingTimeout: Float = 0.5

    static var isTrusted: Bool { AXIsProcessTrusted() }

    /// Shows the system Accessibility prompt if Island is not trusted yet.
    @discardableResult
    static func requestTrust() -> Bool {
        let key = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
        return AXIsProcessTrustedWithOptions([key: true] as CFDictionary)
    }

    /// Performs an action on the focused window of an app, normally the one in front. Returns false when nothing was moved.
    @discardableResult
    static func perform(_ action: Action, in chosen: pid_t? = nil) -> Bool {
        guard isTrusted else { requestTrust(); return false }
        guard let pid = chosen ?? NSWorkspace.shared.frontmostApplication?.processIdentifier else { return false }
        let app = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(app, messagingTimeout)
        guard let window = focusedWindow(of: app), let current = frame(of: window) else { return false }
        return perform(action, on: window, app: app, current: current, before: current)
    }

    /// Snaps a window the user just dropped on a screen edge. `before` is where the window
    /// was when the drag started, so Restore puts it back there.
    @discardableResult
    static func snap(_ window: AXUIElement, to target: CGRect, before: CGRect) -> Bool {
        guard isTrusted else { return false }
        var pid: pid_t = 0
        guard AXUIElementGetPid(window, &pid) == .success else { return false }
        let app = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(app, messagingTimeout)
        apply(target, to: window, app: app, before: before, snapped: true)
        return true
    }

    private static func perform(_ action: Action, on window: AXUIElement, app: AXUIElement,
                                current: CGRect, before: CGRect) -> Bool {
        let screens = Screens.ordered()
        guard let screenIndex = screenIndex(for: current, in: screens) else { return false }
        let usable = Screens.usableFrame(of: screens[screenIndex])

        let target: CGRect
        var snapped = action != .center // Center keeps the window's own size
        switch action {
        case .restore:
            guard let i = historyIndex(of: window) else { return false }
            var original = history[i].original
            // The display it came from may be gone; never send a window off screen.
            if !screens.contains(where: { $0.visibleFrame.intersects(original) }) {
                original = Layout.frame(for: .center, visible: usable, window: original) ?? usable
            }
            setFrame(original, of: window, app: app)
            history.remove(at: i)
            return true
        case .nextDisplay, .prevDisplay:
            guard let next = Layout.displayIndex(from: screenIndex, count: screens.count,
                                                 forward: action == .nextDisplay) else { return false }
            target = Layout.moved(current, from: usable, to: Screens.usableFrame(of: screens[next]))
            // A loose window that only changed display is still loose.
            snapped = historyIndex(of: window).map { history[$0].snapped && near(history[$0].lastSet, current) } ?? false
        default:
            guard let zone = Layout.frame(for: action, visible: usable, window: current) else { return false }
            target = zone
        }

        apply(target, to: window, app: app, before: before, snapped: snapped)
        return true
    }

    private static func apply(_ target: CGRect, to window: AXUIElement, app: AXUIElement, before: CGRect, snapped: Bool) {
        setFrame(target, of: window, app: app)
        keepInside(target, window, app: app)
        // Apps can refuse a size (minimum widths, terminal cell sizes), so record where the
        // window really ended up rather than what was asked for.
        remember(window, before: before, after: frame(of: window) ?? target, snapped: snapped)
    }

    /// Terminals round their size to whole characters, which can push them a few points over the
    /// edge of their zone and onto the window next to it. Asks for a little less until it fits. A
    /// window that will not shrink has reached its smallest size, so it gets its zone back.
    private static func keepInside(_ target: CGRect, _ window: AXUIElement, app: AXUIElement) {
        guard let got = frame(of: window)?.size else { return }
        let over = CGSize(width: got.width - target.width, height: got.height - target.height)
        let wide = over.width > 0.5 && over.width < 24, tall = over.height > 0.5 && over.height < 48
        guard wide || tall else { return }
        for step in 1...3 {
            let cut = CGSize(width: wide ? over.width + CGFloat(step - 1) * 8 : 0, height: tall ? over.height + CGFloat(step - 1) * 16 : 0)
            // The top left corner stays where it is.
            setFrame(CGRect(x: target.minX, y: target.minY + cut.height, width: target.width - cut.width,
                            height: target.height - cut.height), of: window, app: app)
            guard let now = frame(of: window)?.size else { return }
            if !wide || now.width <= target.width + 0.5, !tall || now.height <= target.height + 0.5 { return }
        }
        setFrame(target, of: window, app: app)
    }

    // MARK: - Dragging a snapped window away

    /// A window Island snapped, where it is now, and the size it had before.
    struct Snapped {
        let window: AXUIElement
        let frame: CGRect
        let oldSize: CGSize
    }

    /// Snapped windows that are still in their zone and lie under a point. Asked when the mouse goes
    /// down: once a quick drag is under way, the window is no longer where it was grabbed. Only
    /// windows in the record are asked, so a click anywhere else costs nothing.
    static func snapped(at point: CGPoint) -> [Snapped] {
        history.filter { $0.snapped && $0.lastSet.insetBy(dx: -30, dy: -30).contains(point) }.compactMap { saved in
            AXUIElementSetMessagingTimeout(saved.window, messagingTimeout)
            guard let frame = frame(of: saved.window), frame.contains(point) else { return nil }
            return oldSize(of: saved, at: frame).map { Snapped(window: saved.window, frame: frame, oldSize: $0) }
        }
    }

    private static func oldSize(of saved: Saved, at frame: CGRect) -> CGSize? {
        let size = saved.original.size
        guard saved.snapped, near(saved.lastSet, frame),
              abs(size.width - frame.width) > 2 || abs(size.height - frame.height) > 2 else { return nil }
        return size
    }

    /// Gives a window that is being dragged out of its zone its old size back, under the pointer.
    /// The record stays, so Restore still knows the old place and a new snap keeps the old size.
    static func unsnap(_ item: Snapped, grabbed: CGPoint, cursor: CGPoint) {
        let window = item.window
        var pid: pid_t = 0
        guard AXUIElementGetPid(window, &pid) == .success else { return }
        if let i = historyIndex(of: window) { history[i].snapped = false }
        let app = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(app, messagingTimeout)
        setFrame(Layout.unsnapped(item.frame, to: item.oldSize, grabbed: grabbed, cursor: cursor), of: window, app: app)
    }

    // MARK: - History (for Restore)

    private static func historyIndex(of window: AXUIElement) -> Int? {
        history.firstIndex { CFEqual($0.window, window) }
    }

    private static func remember(_ window: AXUIElement, before: CGRect, after: CGRect, snapped: Bool) {
        if let i = historyIndex(of: window) {
            // If the window was still where Island put it, keep the older original.
            if near(history[i].lastSet, before) {
                history[i].lastSet = after
                history[i].snapped = snapped
                return
            }
            history.remove(at: i)
        }
        history.append(Saved(window: window, original: before, lastSet: after, snapped: snapped))
        if history.count > historyLimit { history.removeFirst(history.count - historyLimit) }
    }

    private static func near(_ a: CGRect, _ b: CGRect) -> Bool {
        abs(a.minX - b.minX) < 30 && abs(a.minY - b.minY) < 30
            && abs(a.width - b.width) < 30 && abs(a.height - b.height) < 30
    }

    // MARK: - Screens

    /// The screen that holds most of the window.
    private static func screenIndex(for window: CGRect, in screens: [NSScreen]) -> Int? {
        guard !screens.isEmpty else { return nil }
        func area(_ s: NSScreen) -> CGFloat {
            let r = s.frame.intersection(window)
            return r.isNull ? 0 : r.width * r.height
        }
        let best = screens.indices.max { area(screens[$0]) < area(screens[$1]) }!
        if area(screens[best]) > 0 { return best }
        return screens.firstIndex { $0 == NSScreen.main } ?? 0
    }

    static func screen(for window: CGRect) -> NSScreen? {
        let screens = Screens.ordered()
        return screenIndex(for: window, in: screens).map { screens[$0] }
    }

    // MARK: - Accessibility

    static func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
        var value: CFTypeRef?
        return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
    }

    static func isFullScreen(_ window: AXUIElement) -> Bool {
        attribute(window, "AXFullScreen") as? Bool ?? false
    }

    private static func focusedWindow(of app: AXUIElement) -> AXUIElement? {
        guard let value = attribute(app, kAXFocusedWindowAttribute),
              CFGetTypeID(value) == AXUIElementGetTypeID() else { return nil }
        let window = value as! AXUIElement
        // Full-screen windows live in their own Space and cannot be moved.
        return isFullScreen(window) ? nil : window
    }

    /// The window under a point given in AppKit coordinates, if it can be moved.
    static func window(at point: CGPoint) -> AXUIElement? {
        let systemWide = AXUIElementCreateSystemWide()
        AXUIElementSetMessagingTimeout(systemWide, messagingTimeout)
        let p = Screens.flip(point)
        var hit: AXUIElement?
        guard AXUIElementCopyElementAtPosition(systemWide, Float(p.x), Float(p.y), &hit) == .success,
              let element = hit else { return nil }

        var window: AXUIElement?
        if attribute(element, kAXRoleAttribute) as? String == kAXWindowRole {
            window = element
        } else if let value = attribute(element, kAXWindowAttribute), CFGetTypeID(value) == AXUIElementGetTypeID() {
            window = (value as! AXUIElement)
        }
        guard let window, !isFullScreen(window) else { return nil }
        return window
    }

    /// Current frame in AppKit coordinates.
    static func frame(of window: AXUIElement) -> CGRect? {
        guard let p = attribute(window, kAXPositionAttribute), CFGetTypeID(p) == AXValueGetTypeID(),
              let s = attribute(window, kAXSizeAttribute), CFGetTypeID(s) == AXValueGetTypeID() else { return nil }
        var position = CGPoint.zero, size = CGSize.zero
        guard AXValueGetValue(p as! AXValue, .cgPoint, &position),
              AXValueGetValue(s as! AXValue, .cgSize, &size) else { return nil }
        return Screens.flip(CGRect(origin: position, size: size))
    }

    private static func setFrame(_ appKitFrame: CGRect, of window: AXUIElement, app: AXUIElement) {
        let target = Screens.flip(appKitFrame)
        var origin = target.origin, size = target.size
        guard let positionValue = AXValueCreate(.cgPoint, &origin),
              let sizeValue = AXValueCreate(.cgSize, &size) else { return }

        // Chromium and Electron apps animate or ignore frames while this is on.
        let enhanced = attribute(app, "AXEnhancedUserInterface") as? Bool ?? false
        if enhanced { AXUIElementSetAttributeValue(app, "AXEnhancedUserInterface" as CFString, kCFBooleanFalse) }

        // Size, position, size again: macOS clamps the size to the display the window is on,
        // so the first size can be cut short before the window has moved.
        AXUIElementSetAttributeValue(window, kAXSizeAttribute as CFString, sizeValue)
        AXUIElementSetAttributeValue(window, kAXPositionAttribute as CFString, positionValue)
        AXUIElementSetAttributeValue(window, kAXSizeAttribute as CFString, sizeValue)

        if enhanced { AXUIElementSetAttributeValue(app, "AXEnhancedUserInterface" as CFString, kCFBooleanTrue) }
    }
}
