import AppKit
import ApplicationServices

/// The window's number in the system window list. Not in Apple's public headers, but long used by
/// window managers (Rectangle included). Needed to find a window in the Stage Manager strip.
@_silgen_name("_AXUIElementGetWindow")
private func _AXUIElementGetWindow(_ element: AXUIElement, _ id: UnsafeMutablePointer<CGWindowID>) -> AXError

/// Finds groups of similar windows and lays a group out side by side.
enum WindowGroups {
    struct Group {
        let title: String
        let windows: [AXUIElement]
    }

    /// The last group laid out and where its windows were, so it can be put back.
    private static var lastMove: [(window: AXUIElement, frame: CGRect)] = []
    static var canPutBack: Bool { !lastMove.isEmpty }

    // MARK: - Finding groups

    static func suggested() -> [Group] {
        let open = openWindows()
        return Similar.suggestions(for: open.map(\.info)).map { suggestion in
            var apps: [String] = []
            for i in suggestion.members where !apps.contains(open[i].info.app) { apps.append(open[i].info.app) }
            let list = apps.joined(separator: ", ")
            return Group(title: list == suggestion.name ? list : "\(suggestion.name): \(list)",
                         windows: suggestion.members.map { open[$0].window })
        }
    }

    /// Ordinary windows of every app in the Dock, front to back. Minimized and full-screen ones are left out.
    private static func openWindows() -> [(window: AXUIElement, info: WindowInfo)] {
        let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
        let order = list.compactMap { $0[kCGWindowNumber as String] as? CGWindowID }
        var found: [(window: AXUIElement, info: WindowInfo, rank: Int)] = []

        for app in NSWorkspace.shared.runningApplications where app.activationPolicy == .regular && !app.isHidden {
            let element = AXUIElementCreateApplication(app.processIdentifier)
            // This runs as the panel opens, so a hung app gets very little time.
            AXUIElementSetMessagingTimeout(element, 0.1)
            guard let windows = WindowMover.attribute(element, kAXWindowsAttribute) as? [AXUIElement] else { continue }
            let category = category(of: app)
            for window in windows {
                guard WindowMover.attribute(window, kAXSubroleAttribute) as? String == kAXStandardWindowSubrole,
                      WindowMover.attribute(window, kAXMinimizedAttribute) as? Bool != true,
                      !WindowMover.isFullScreen(window) else { continue }
                let info = WindowInfo(app: app.localizedName ?? "", bundleID: app.bundleIdentifier ?? "",
                                      category: category)
                let rank = id(of: window).flatMap { order.firstIndex(of: $0) } ?? Int.max
                found.append((window, info, rank))
            }
        }
        return found.sorted { $0.rank < $1.rank }.map { ($0.window, $0.info) }
    }

    /// Read from the app's files once; it does not change while the app is installed.
    private static func category(of app: NSRunningApplication) -> String {
        let key = app.bundleIdentifier ?? ""
        if let known = categories[key] { return known }
        let found = app.bundleURL.flatMap { Bundle(url: $0) }?
            .object(forInfoDictionaryKey: "LSApplicationCategoryType") as? String ?? ""
        categories[key] = found
        return found
    }
    private static var categories: [String: String] = [:]

    private static func id(of window: AXUIElement) -> CGWindowID? {
        var id: CGWindowID = 0
        return _AXUIElementGetWindow(window, &id) == .success ? id : nil
    }

    // MARK: - Laying a group out

    /// Brings the group together on the display its front window is on.
    ///
    /// Every window gets its final frame first, while the ones in the Stage Manager strip are still
    /// out of sight. Stage Manager then takes each one straight to its place. Moving windows after
    /// they arrive shows a slide to the old place and then a jump.
    static func arrange(_ group: Group) {
        let items = group.windows.compactMap { window in WindowMover.frame(of: window).map { (window: window, frame: $0) } }
        guard let first = items.first, let screen = WindowMover.screen(for: first.frame) else { return }
        lastMove = items
        run += 1
        let usable = Screens.usableFrame(of: screen)
        // Asked before anything moves. A window from another display is not on this stage either.
        let away = StageManager.isOn && items.contains { WindowMover.screen(for: $0.frame) != screen }
        let joining = StageManager.isOn ? items.dropFirst().filter { item in
            WindowMover.screen(for: item.frame) != screen || stripNumber(of: item.window, on: screen) != nil
        }.map(\.window) : []
        let clicks = away ? [] : piles(joining, on: screen)
        let firstInStrip = stripNumber(of: first.window, on: screen)

        holderSlides = firstInStrip != nil
        arrived = false
        let placed = place(items, in: usable, needs: items.map { knownNeeds[appID(of: $0.window)] ?? .zero })
        if !StageManager.isOn {
            for item in items.reversed() { AXUIElementPerformAction(item.window, kAXRaiseAction as CFString) }
        }
        bringForward(first.window)
        let turn = run
        let finish = {
            if !joining.isEmpty, !arrived { bringForward(first.window) }
            settle(items, on: screen, was: usable, placed: placed, passes: 2, turn: turn)
        }
        // If the first window was in the strip too, let it get most of the way onto the stage.
        let width = (WindowMover.frame(of: first.window) ?? first.frame).width
        wait(until: {
            guard let number = firstInStrip else { return true }
            return (StageManager.drawnFrame(of: number)?.width ?? 0) > width * 0.3
        }) {
            guard turn == run else { return }
            if away { join(joining, on: screen, turn: turn, then: finish) } else {
                click(clicks, for: joining, on: screen, turn: turn, then: finish)
            }
        }
    }

    static func putBack() {
        run += 1
        for item in lastMove { WindowMover.snap(item.window, to: item.frame, before: item.frame) }
        lastMove = []
    }

    /// Goes up with every click, so steps still waiting from an earlier one stop.
    private static var run = 0

    /// Sizes apps refused to go below, by app, so the next layout is right the first time.
    private static var knownNeeds: [String: CGSize] = [:]

    private static func pid(of window: AXUIElement) -> pid_t {
        var pid: pid_t = 0
        return AXUIElementGetPid(window, &pid) == .success ? pid : 0
    }

    private static func appID(of window: AXUIElement) -> String {
        NSRunningApplication(processIdentifier: pid(of: window))?.bundleIdentifier ?? ""
    }

    /// Gives every window its frame. Apps can refuse to get as small as asked, and there is no way
    /// to know before trying, so the layout is worked out again with what was learned. Shrinking a
    /// neighbour can reveal its limit too, hence up to three rounds. Last, neighbours are moved up
    /// against each other. Returns the sizes needed and the frames given.
    private static func place(_ items: [(window: AXUIElement, frame: CGRect)], in usable: CGRect,
                              needs: [CGSize]) -> (needs: [CGSize], targets: [CGRect]) {
        var needs = needs, targets: [CGRect] = []
        for _ in 0..<3 {
            targets = Layout.fitted(needs: needs, visible: usable)
            for (item, target) in zip(items, targets) {
                let now = WindowMover.frame(of: item.window) ?? item.frame
                if now != target { WindowMover.snap(item.window, to: target, before: now) }
            }
            let learned = self.learned(items, targets: targets, needs: needs)
            if learned == needs { break }
            needs = learned
        }
        let sizes = zip(items, targets).map { WindowMover.frame(of: $0.window)?.size ?? $1.size }
        let snug = Layout.snug(targets: targets, sizes: sizes, visible: usable)
        for (i, item) in items.enumerated() where snug[i] != targets[i] {
            let now = WindowMover.frame(of: item.window) ?? item.frame
            // A window that already ends where its neighbour starts stays as it is.
            let there = abs(now.minX - snug[i].minX) < 1 && abs(now.maxY - snug[i].maxY) < 1
                && abs(now.width - snug[i].width) < 1 && abs(now.height - snug[i].height) < 1
            if !there { WindowMover.snap(item.window, to: snug[i], before: now) }
        }
        return (needs, snug)
    }

    private static func learned(_ items: [(window: AXUIElement, frame: CGRect)], targets: [CGRect], needs: [CGSize]) -> [CGSize] {
        var needs = needs
        for (i, item) in items.enumerated() {
            guard let size = WindowMover.frame(of: item.window)?.size else { continue }
            if size.width > targets[i].width + 0.5 { needs[i].width = size.width }
            if size.height > targets[i].height + 0.5 { needs[i].height = size.height }
            if needs[i] != .zero { knownNeeds[appID(of: item.window)] = needs[i] }
        }
        return needs
    }

    /// Checks the result once the windows are on stage, and corrects it only if something is off:
    /// an app that settled on its size late, or a strip that emptied and gave its room back.
    private static func settle(_ items: [(window: AXUIElement, frame: CGRect)], on screen: NSScreen, was: CGRect,
                               placed: (needs: [CGSize], targets: [CGRect]), passes: Int, turn: Int) {
        guard passes > 0 else { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) {
            guard turn == run else { return }
            let usable = Screens.usableFrame(of: screen)
            let learned = self.learned(items, targets: placed.targets, needs: placed.needs)
            guard usable != was || learned != placed.needs else { return }
            settle(items, on: screen, was: usable, placed: place(items, in: usable, needs: learned), passes: passes - 1, turn: turn)
        }
    }

    private static func bringForward(_ window: AXUIElement) {
        AXUIElementPerformAction(window, kAXRaiseAction as CFString)
        var pid: pid_t = 0
        guard AXUIElementGetPid(window, &pid) == .success else { return }
        AXUIElementSetAttributeValue(AXUIElementCreateApplication(pid), kAXFrontmostAttribute as CFString, kCFBooleanTrue)
    }

    // MARK: - Stage Manager

    /// The window's number if it is in this display's strip, otherwise nil.
    private static func stripNumber(of window: AXUIElement, on screen: NSScreen) -> CGWindowID? {
        guard StageManager.isOn, let number = id(of: window),
              StageManager.stripItem(holding: number, on: screen) != nil else { return nil }
        return number
    }

    /// Stage Manager shows one set of windows at a time, and raising a window swaps the set. Adding
    /// one to the current set takes a Shift-click on its thumbnail in the strip.
    ///
    /// The clicks do not wait for each other's animation, so the windows come in together. Any
    /// window still in the strip at the end gets one more try.
    private static func click(_ clicks: [CGWindowID], for windows: [AXUIElement], on screen: NSScreen, turn: Int,
                              retry: Bool = true, then done: @escaping () -> Void) {
        guard !windows.isEmpty else { done(); return }
        bringIn(windows, clicks: clicks, turn: turn)
        // The strip cannot be read while it animates, so an empty answer is only believed later.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.7) {
            guard turn == run else { return }
            let missed = windows.filter { stripNumber(of: $0, on: screen) != nil }
            if missed.isEmpty || !retry { done() } else { join(missed, on: screen, turn: turn, retry: false, then: done) }
        }
    }

    /// Clicks the thumbnails, then cuts the slide short. Stage Manager slides a joining window into
    /// place over about half a second, and that cannot be turned off. Hiding the app once its window
    /// has set off ends the slide, and the window comes back where it belongs. When something about
    /// this fails, the normal slide is what is left.
    private static func bringIn(_ windows: [AXUIElement], clicks: [CGWindowID], turn: Int, rounds: Int = 4) {
        // The group's first window holds the stage. Hiding its app could hand the stage to another
        // group, so it has to wait until the others are there.
        guard !clicks.isEmpty, let holder = lastMove.first?.window else { return }
        let others = windows.filter { pid(of: $0) != pid(of: holder) && !hasWindowElsewhere(pid(of: $0), than: holder) }
        // A click on a pile can bring in any window of that app, so watch the app, not one window.
        let resting = others.map { (window: $0, frame: id(of: $0).flatMap(StageManager.drawnFrame(of:))) }
        let clicked = others.filter { id(of: $0).map(clicks.contains) == true }.map(pid(of:))
        StageManager.addToStage(clicks)
        guard !clicked.isEmpty else { return }
        func setOff() -> Bool {
            let moved = resting.filter { id(of: $0.window).flatMap(StageManager.drawnFrame(of:)) != $0.frame }.map { pid(of: $0.window) }
            return clicked.allSatisfy(moved.contains)
        }
        wait(until: setOff, every: 0.004, tries: 40) {
            blink(others.filter { clicked.contains(pid(of: $0)) }) {
                guard turn == run else { return }
                // With one window added at a time, the app's next window is still in the strip.
                let left = others.filter(isSmall)
                if !left.isEmpty, left.count < others.count, rounds > 1 {
                    var apps: [pid_t] = []
                    let next = left.filter { w in defer { apps.append(pid(of: w)) }; return !apps.contains(pid(of: w)) }
                    bringIn(left, clicks: next.compactMap(id(of:)), turn: turn, rounds: rounds - 1)
                    return
                }
                guard left.isEmpty else { return }
                arrived = true
                if holderSlides, isSmall(holder) { blink([holder]) { bringForward(holder) } } else { bringForward(holder) }
            }
        }
    }
    private static var holderSlides = false
    /// The group is in place and its first window has the focus. Taking the focus again later would
    /// pull it away from whatever was clicked in the meantime.
    private static var arrived = false

    /// Hiding an app also hides its windows on other displays and in full screen, so apps with one
    /// of those keep the slide.
    private static func hasWindowElsewhere(_ app: pid_t, than holder: AXUIElement) -> Bool {
        let element = AXUIElementCreateApplication(app)
        AXUIElementSetMessagingTimeout(element, 0.1)
        let windows = WindowMover.attribute(element, kAXWindowsAttribute) as? [AXUIElement] ?? []
        if windows.contains(where: WindowMover.isFullScreen) { return true }
        guard NSScreen.screens.count > 1, let home = WindowMover.frame(of: holder).flatMap(WindowMover.screen(for:)) else { return false }
        return StageManager.drawnFrames(ofApp: app).contains { WindowMover.screen(for: $0) != home }
    }

    /// True while a window is drawn smaller than it is: in the strip, or on its way to or from it.
    private static func isSmall(_ window: AXUIElement) -> Bool {
        guard let drawn = id(of: window).flatMap(StageManager.drawnFrame(of:)),
              let real = WindowMover.frame(of: window) else { return false }
        return drawn.width < real.width - 2
    }

    /// Hides the windows' apps and shows them again as soon as they are gone from the screen.
    private static func blink(_ windows: [AXUIElement], then next: @escaping () -> Void) {
        let apps = Set(windows.map(pid(of:))).compactMap(NSRunningApplication.init(processIdentifier:)).filter { !$0.isHidden }
        let numbers = windows.compactMap(id(of:))
        apps.forEach { $0.hide() }
        wait(until: { numbers.allSatisfy { StageManager.drawnFrame(of: $0) == nil } }, every: 0.004, tries: 40) {
            apps.forEach { $0.unhide() }
            let back = { numbers.allSatisfy { StageManager.drawnFrame(of: $0) != nil } }
            wait(until: back, every: 0.004, tries: 40) {
                // Never leave an app hidden because it was too busy to listen the first time. Once it
                // has been back, leave it alone: hiding it after that is the user's choice.
                if !back() { wait(until: { apps.forEach { $0.unhide() }; return back() }, every: 0.2, tries: 15) {} }
                next()
            }
        }
    }

    /// Adds windows once they are resting in the strip. One coming from another display takes a
    /// moment to land there, and a click on it while it travels is lost.
    private static func join(_ windows: [AXUIElement], on screen: NSScreen, turn: Int, retry: Bool = true,
                             then done: @escaping () -> Void) {
        var last: [CGRect?] = []
        wait(until: {
            guard windows.allSatisfy({ stripNumber(of: $0, on: screen) != nil }) else { return false }
            let frames = windows.compactMap(id(of:)).map(StageManager.drawnFrame(of:))
            defer { last = frames }
            return frames == last
        }) {
            guard turn == run else { return }
            click(piles(windows, on: screen), for: windows, on: screen, turn: turn, retry: retry, then: done)
        }
    }

    /// One window from each strip thumbnail. Windows of one app share a thumbnail, and one click may
    /// bring them all in, so a second click at once could hit whatever is there by then.
    private static func piles(_ windows: [AXUIElement], on screen: NSScreen) -> [CGWindowID] {
        var seen: [AXUIElement] = [], result: [CGWindowID] = []
        for number in windows.compactMap(id(of:)) {
            guard let item = StageManager.stripItem(holding: number, on: screen),
                  !seen.contains(where: { CFEqual($0, item) }) else { continue }
            seen.append(item)
            result.append(number)
        }
        return result
    }

    /// Runs `next` as soon as `ready` is true, or once the tries run out (by default, after a second).
    private static func wait(until ready: @escaping () -> Bool, every step: Double = 0.02, tries: Int = 50,
                             then next: @escaping () -> Void) {
        if tries <= 0 || ready() { next(); return }
        DispatchQueue.main.asyncAfter(deadline: .now() + step) { wait(until: ready, every: step, tries: tries - 1, then: next) }
    }
}
