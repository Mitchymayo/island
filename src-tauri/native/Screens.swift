import AppKit

/// Screen geometry shared by the hotkeys and drag snapping.
enum Screens {
    /// Displays ordered left to right, then bottom to top.
    static func ordered() -> [NSScreen] {
        NSScreen.screens.sorted {
            $0.frame.minX != $1.frame.minX ? $0.frame.minX < $1.frame.minX : $0.frame.minY < $1.frame.minY
        }
    }

    /// Accessibility and Quartz use the top-left of the primary display with y growing down.
    /// AppKit uses the bottom-left with y growing up. The flip is its own inverse.
    static func flip(_ r: CGRect) -> CGRect {
        let primaryTop = NSScreen.screens.first?.frame.maxY ?? 0
        return CGRect(x: r.minX, y: primaryTop - r.maxY, width: r.width, height: r.height)
    }

    static func flip(_ p: CGPoint) -> CGPoint {
        CGPoint(x: p.x, y: (NSScreen.screens.first?.frame.maxY ?? 0) - p.y)
    }

    /// The area windows may be snapped into: the visible frame (no menu bar or Dock),
    /// minus the Stage Manager strip when that screen is showing one.
    static func usableFrame(of screen: NSScreen) -> CGRect {
        guard StageManager.reservesStrip(on: screen) else { return screen.visibleFrame }
        return Layout.reservingStrip(screen.visibleFrame, width: StageManager.stripWidth,
                                     onRight: StageManager.stripOnRight)
    }

    static func screen(containing point: CGPoint) -> NSScreen? {
        NSScreen.screens.first { $0.frame.insetBy(dx: -1, dy: -1).contains(point) }
    }
}

/// Reads Stage Manager's state so snapped windows leave its strip of recent apps uncovered.
/// A window that overlaps the strip makes macOS slide the strip off screen.
enum StageManager {
    /// Width kept clear for the strip. Same default Rectangle uses.
    static let stripWidth: CGFloat = 190

    private static let domain = "com.apple.WindowManager" as CFString

    private static func flag(_ key: String) -> Bool {
        CFPreferencesAppSynchronize(domain)
        return CFPreferencesCopyAppValue(key as CFString, domain) as? Bool ?? false
    }

    /// Stage Manager is switched on.
    static var isOn: Bool { flag("GloballyEnabled") }

    /// "Show recent apps in Stage Manager" is off, so there is no strip to protect.
    static var stripHidden: Bool { flag("AutoHide") }

    /// The strip sits on the left unless the Dock is there, in which case it moves to the right.
    static var stripOnRight: Bool {
        CFPreferencesAppSynchronize("com.apple.dock" as CFString)
        return CFPreferencesCopyAppValue("orientation" as CFString, "com.apple.dock" as CFString) as? String == "left"
    }

    /// True when this screen has a strip with at least one app in it.
    static func reservesStrip(on screen: NSScreen) -> Bool {
        guard isOn, !stripHidden else { return false }
        guard let thumbnails = stripThumbnails() else { return true } // cannot tell: play safe
        let onRight = stripOnRight
        let screens = NSScreen.screens
        // Each thumbnail belongs to the screen whose strip edge it is closest to. When the
        // strip is slid away, its thumbnails sit just past that edge, so nearness still works.
        func distance(_ thumb: CGRect, _ s: NSScreen) -> CGFloat? {
            let frame = Screens.flip(s.frame) // Quartz coordinates, like the thumbnails
            guard thumb.maxY > frame.minY, thumb.minY < frame.maxY else { return nil }
            return abs(thumb.midX - (onRight ? frame.maxX : frame.minX))
        }
        return thumbnails.contains { thumb in
            guard let mine = distance(thumb, screen) else { return false }
            return !screens.contains { other in
                other != screen && (distance(thumb, other) ?? .infinity) < mine
            }
        }
    }

    /// Where a window is drawn right now, in AppKit coordinates. For a window in the strip that is
    /// its thumbnail. Unlike the strip's accessibility items, this can be read during an animation.
    static func drawnFrame(of window: CGWindowID) -> CGRect? {
        drawnWindows().first { $0.number == window }.map { Screens.flip($0.frame) }
    }

    /// Where all of an app's windows are drawn right now, in AppKit coordinates.
    static func drawnFrames(ofApp pid: pid_t) -> [CGRect] {
        drawnWindows().filter { $0.pid == pid }.map { Screens.flip($0.frame) }
    }

    /// Ordinary windows on screen, front to back (Quartz coordinates).
    private static func drawnWindows() -> [(number: CGWindowID, owner: String, pid: pid_t, frame: CGRect)] {
        let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
        return list.compactMap { info in
            guard info[kCGWindowLayer as String] as? Int == 0,
                  let number = info[kCGWindowNumber as String] as? CGWindowID,
                  let bounds = info[kCGWindowBounds as String] as? NSDictionary,
                  let frame = CGRect(dictionaryRepresentation: bounds) else { return nil }
            return (number, info[kCGWindowOwnerName as String] as? String ?? "", info[kCGWindowOwnerPID as String] as? pid_t ?? 0, frame)
        }
    }

    /// Shift-clicks thumbnails, which adds their windows to the ones already on stage. A thumbnail
    /// also offers an "AXAddToStage" action, but on macOS 27 that reports success and does nothing,
    /// and a click sent only to the strip's process is ignored. So these are real clicks, with the
    /// pointer hidden and put back after them. A thumbnail covered by something else is skipped.
    /// Only call this for windows that are in the strip.
    static func addToStage(_ windows: [CGWindowID]) {
        guard !windows.isEmpty else { return }
        // Looked up once, before the first click: the thumbnails start moving after it.
        let drawn = drawnWindows()
        let points = windows.compactMap { window -> CGPoint? in
            guard let frame = drawn.first(where: { $0.number == window })?.frame else { return nil }
            let point = CGPoint(x: frame.midX, y: frame.midY)
            // Never click something else that happens to cover the strip.
            guard let top = drawn.first(where: { $0.frame.contains(point) }),
                  top.number == window || top.owner == "WindowManager" else { return nil }
            return point
        }
        guard !points.isEmpty else { return }

        let pointer = CGEvent(source: nil)?.location
        HiddenPointer.hide()
        defer { HiddenPointer.show() }
        for point in points {
            for type in [CGEventType.leftMouseDown, .leftMouseUp] {
                guard let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: point,
                                          mouseButton: .left) else { continue }
                event.flags = .maskShift
                event.setIntegerValueField(.mouseEventClickState, value: 1)
                event.post(tap: .cghidEventTap)
                usleep(1_000)
            }
        }
        if let pointer { CGWarpMouseCursorPosition(pointer) }
        // Let the pointer land back before it is shown again.
        usleep(16_000)
    }

    /// The strip thumbnail that stands for a window (or for a pile of windows with it in).
    static func stripItem(holding window: CGWindowID, on screen: NSScreen) -> AXUIElement? {
        guard let manager = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.WindowManager").first
        else { return nil }
        func children(_ element: AXUIElement) -> [AXUIElement] {
            WindowMover.attribute(element, kAXChildrenAttribute) as? [AXUIElement] ?? []
        }
        // One group per display, each holding a strip, each holding the thumbnails.
        let app = AXUIElementCreateApplication(manager.processIdentifier)
        AXUIElementSetMessagingTimeout(app, 0.5)
        return children(app).flatMap(children).flatMap(children).first {
            guard (WindowMover.attribute($0, "AXWindowsIDs") as? [CGWindowID])?.contains(window) == true,
                  let frame = WindowMover.frame(of: $0) else { return false }
            return screen.frame.contains(CGPoint(x: frame.midX, y: frame.midY))
        }
    }

    /// Frames of the strip's app thumbnails (Quartz coordinates), or nil if the window list
    /// could not be read. Only the owner name and bounds are used, which need no permission.
    private static func stripThumbnails() -> [CGRect]? {
        guard let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]],
              !list.isEmpty else { return nil }
        return list.compactMap { info in
            guard info[kCGWindowOwnerName as String] as? String == "WindowManager",
                  info[kCGWindowLayer as String] as? Int == 0,
                  let bounds = info[kCGWindowBounds as String] as? NSDictionary,
                  let rect = CGRect(dictionaryRepresentation: bounds) else { return nil }
            return rect
        }
    }
}

/// Hides the pointer while Island clicks. macOS only lets the front app do that unless the
/// connection asks for "SetsCursorInBackground", which is not in Apple's public headers. If a
/// future macOS drops it, the pointer simply stays visible.
private enum HiddenPointer {
    private typealias Connection = @convention(c) () -> Int32
    private typealias SetProperty = @convention(c) (Int32, Int32, CFString, CFTypeRef) -> Int32

    private static let allowed: Bool = {
        let all = UnsafeMutableRawPointer(bitPattern: -2) // RTLD_DEFAULT
        guard let c = dlsym(all, "CGSMainConnectionID") ?? dlsym(all, "_CGSDefaultConnection"),
              let p = dlsym(all, "CGSSetConnectionProperty") else { return false }
        let id = unsafeBitCast(c, to: Connection.self)()
        return unsafeBitCast(p, to: SetProperty.self)(id, id, "SetsCursorInBackground" as CFString, kCFBooleanTrue) == 0
    }()

    static func hide() { if allowed { CGDisplayHideCursor(CGMainDisplayID()) } }
    static func show() { if allowed { CGDisplayShowCursor(CGMainDisplayID()) } }
}
