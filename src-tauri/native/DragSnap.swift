import AppKit

/// The translucent preview that shows where a dragged window will land.
final class Footprint {
    private let window: NSWindow

    init() {
        window = NSWindow(contentRect: .zero, styleMask: .borderless, backing: .buffered, defer: true)
        window.isOpaque = false
        window.backgroundColor = .clear
        window.hasShadow = false
        window.ignoresMouseEvents = true
        window.isReleasedWhenClosed = false
        window.level = .floating
        window.collectionBehavior = [.transient, .ignoresCycle, .canJoinAllSpaces]

        let view = NSView()
        view.wantsLayer = true
        view.layer?.cornerRadius = 12
        view.layer?.borderWidth = 2
        view.layer?.backgroundColor = NSColor.controlAccentColor.withAlphaComponent(0.22).cgColor
        view.layer?.borderColor = NSColor.controlAccentColor.withAlphaComponent(0.75).cgColor
        window.contentView = view
    }

    func show(_ frame: CGRect) {
        window.setFrame(frame.insetBy(dx: 5, dy: 5), display: true)
        window.orderFrontRegardless()
    }

    func hide() {
        window.orderOut(nil)
    }
}

/// Watches the mouse. Snaps a window when it is dragged to a screen edge, and gives a snapped
/// window its old size back when it is dragged away.
/// The monitors only observe events; they cannot block or change them.
final class DragSnapper {
    static let shared = DragSnapper()

    private enum State {
        case idle
        case pressed(at: CGPoint)   // mouse is down, nothing decided yet
        case watching               // a window is under the cursor; is it being moved?
        case moving                 // yes: show previews at the edges
        case ignored                // a resize, a click in content, or no window
    }

    private var monitors: [Any] = []
    private var state = State.idle
    private var window: AXUIElement?
    private var startFrame = CGRect.zero
    private var pressedAt = CGPoint.zero
    private static let pull: CGFloat = 12
    private var lastCheck: TimeInterval = 0
    private var target: CGRect?
    /// Snapped windows that were under the pointer when the mouse went down.
    private var held: [WindowMover.Snapped] = []
    private var gaveBack = false
    private var lastHeldCheck: TimeInterval = 0
    /// Counts presses, so a check from an earlier drag never touches a later one.
    private var press = 0
    private var usableCache: [NSScreen: CGRect] = [:]
    private let footprint = Footprint()

    /// Dragging to a screen edge snaps.
    private(set) var isEnabled = false
    /// Dragging a snapped window away brings back the size it had before.
    private(set) var restoresSize = false

    func set(snaps: Bool, restores: Bool) {
        guard snaps != isEnabled || restores != restoresSize else { return }
        stop()
        isEnabled = snaps
        restoresSize = restores
        start()
    }

    private func start() {
        guard monitors.isEmpty, isEnabled || restoresSize else { return }
        let add = { (mask: NSEvent.EventTypeMask, handler: @escaping (NSEvent) -> Void) in
            if let monitor = NSEvent.addGlobalMonitorForEvents(matching: mask, handler: handler) {
                self.monitors.append(monitor)
            }
        }
        add(.leftMouseDown) { [weak self] _ in self?.mouseDown() }
        add(.leftMouseDragged) { [weak self] event in self?.mouseDragged(event) }
        add(.leftMouseUp) { [weak self] _ in self?.mouseUp() }
    }

    private func stop() {
        monitors.forEach(NSEvent.removeMonitor)
        monitors.removeAll()
        reset()
    }

    private func reset() {
        footprint.hide()
        state = .idle
        window = nil
        target = nil
        held = []
        gaveBack = false
        usableCache.removeAll()
    }

    private func mouseDown() {
        reset()
        press += 1
        pressedAt = NSEvent.mouseLocation
        state = .pressed(at: pressedAt)
        if restoresSize, WindowMover.isTrusted { held = WindowMover.snapped(at: pressedAt) }
    }

    private func mouseDragged(_ event: NSEvent) {
        let cursor = NSEvent.mouseLocation
        if case .moving = state {} else if event.timestamp - lastHeldCheck > 0.05 {
            lastHeldCheck = event.timestamp
            _ = pickUpHeld()
        }
        switch state {
        case .idle, .ignored:
            return

        case .pressed(let origin):
            guard hypot(cursor.x - origin.x, cursor.y - origin.y) > 4 else { return }
            guard WindowMover.isTrusted, let hit = WindowMover.window(at: origin),
                  let frame = WindowMover.frame(of: hit) else {
                state = .ignored
                return
            }
            window = hit
            startFrame = frame
            lastCheck = event.timestamp
            state = .watching

        case .watching:
            // Reading a frame asks the other app, so do it at most 20 times a second.
            guard event.timestamp - lastCheck > 0.05, let window else { return }
            lastCheck = event.timestamp
            guard let frame = WindowMover.frame(of: window) else {
                state = .ignored
                return
            }
            if abs(frame.width - startFrame.width) > 2 || abs(frame.height - startFrame.height) > 2 {
                state = .ignored // the user is resizing, not moving
            } else if abs(frame.minX - startFrame.minX) > 2 || abs(frame.minY - startFrame.minY) > 2 {
                state = .moving
                giveOldSizeBack(cursor)
                updatePreview(cursor)
            }

        case .moving:
            giveOldSizeBack(cursor)
            updatePreview(cursor)
        }
    }

    /// The window has moved since the press and kept its size, so it is the one being dragged.
    private func wasDragged(_ item: WindowMover.Snapped) -> Bool {
        guard let now = WindowMover.frame(of: item.window),
              abs(now.width - item.frame.width) <= 2, abs(now.height - item.frame.height) <= 2 else { return false }
        return abs(now.minX - item.frame.minX) > 2 || abs(now.minY - item.frame.minY) > 2
    }

    /// Starts the move as soon as a snapped window is seen leaving its zone, without asking what is
    /// under the pointer: on a quick drag that is already something else.
    private func pickUpHeld() -> Bool {
        guard let item = held.first(where: wasDragged) else { return false }
        window = item.window
        startFrame = item.frame
        state = .moving
        return true
    }

    private func pulled(to cursor: CGPoint) -> Bool {
        hypot(cursor.x - pressedAt.x, cursor.y - pressedAt.y) > Self.pull
    }

    /// Waits for a real pull, so a nudge or a shaky click leaves the window in its zone.
    private func giveOldSizeBack(_ cursor: CGPoint) {
        guard !gaveBack, pulled(to: cursor), let window, let item = held.first(where: { CFEqual($0.window, window) }) else { return }
        gaveBack = true
        WindowMover.unsnap(item, grabbed: pressedAt, cursor: cursor)
    }

    private func updatePreview(_ cursor: CGPoint) {
        guard isEnabled, let screen = Screens.screen(containing: cursor),
              let action = Layout.edgeAction(cursor: cursor, screen: screen.frame) else {
            target = nil
            footprint.hide()
            return
        }
        let usable = usableCache[screen] ?? Screens.usableFrame(of: screen)
        usableCache[screen] = usable
        let frame = Layout.frame(for: action, visible: usable, window: startFrame)
        if frame != target {
            target = frame
            if let frame { footprint.show(frame) } else { footprint.hide() }
        }
    }

    /// Makes sure the old size is back once the window has been let go. Apps report where a window
    /// is with a delay, and some drop a size that is set while the drag is still going on.
    private func settle(_ items: [WindowMover.Snapped], grabbed: CGPoint, dropped: CGPoint, press: Int, tries: Int) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.06) { [weak self] in
            guard let self, self.press == press else { return } // the next press has begun
            if let item = items.first(where: self.wasDragged) { WindowMover.unsnap(item, grabbed: grabbed, cursor: dropped) }
            if tries > 1 { self.settle(items, grabbed: grabbed, dropped: dropped, press: press, tries: tries - 1) }
        }
    }

    private func mouseUp() {
        defer { reset() }
        let cursor = NSEvent.mouseLocation
        if case .moving = state {} else if pickUpHeld() { updatePreview(cursor) }
        if !held.isEmpty, target == nil, pulled(to: cursor) {
            settle(held, grabbed: pressedAt, dropped: cursor, press: press, tries: 4)
        }
        guard case .moving = state, let window, let target else { return }
        let before = startFrame
        // Give the app a moment to finish its own handling of the drop.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) {
            WindowMover.snap(window, to: target, before: before)
        }
    }
}
