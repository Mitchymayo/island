// Every app on one full-screen grid, like the Launchpad macOS 26 removed. Type to search, turn
// pages with the arrow keys or a swipe, drop an app on another to make a folder, and right-click
// to hide an app or change the grid.
import AppKit
import Carbon.HIToolbox
import SwiftUI

struct GridApp: Identifiable, Hashable { let id: String; let name: String; let category: String }

/// A place on the grid: one app, or a folder of them.
struct Slot: Codable, Identifiable, Hashable { var id = UUID().uuidString; var name = ""; var apps: [String] }

final class GridModel: ObservableObject {
    @Published var apps: [String: GridApp] = [:]
    @Published var slots: [Slot] = [] { didSet { save() } }
    @Published var hidden: Set<String> = [] { didSet { save() } }
    @Published var widgets = true { didSet { save() } }
    @Published var note = "" { didSet { save() } }
    @Published var large = false { didSet { save() } }
    @Published var query = "" { didSet { page = 0; picked = 0 } }
    @Published var page = 0
    @Published var picked = 0
    @Published var folder: String?
    @Published var editing = false
    private var loaded = false

    private struct Saved: Codable { var slots: [Slot]; var hidden: Set<String>; var widgets: Bool; var note: String; var large: Bool }
    private var file: URL { FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Application Support/Island/apps.json") }
    private func save() {
        guard loaded else { return }
        try? JSONEncoder().encode(Saved(slots: slots, hidden: hidden, widgets: widgets, note: note, large: large)).write(to: file, options: .atomic)
    }

    func load() {
        loaded = false
        if let d = try? Data(contentsOf: file), let s = try? JSONDecoder().decode(Saved.self, from: d) { (slots, hidden, widgets, note, large) = (s.slots, s.hidden, s.widgets, s.note, s.large) }
        var found: [String: GridApp] = [:]
        let fm = FileManager.default
        let roots = ["/Applications", "/Applications/Utilities", "/System/Applications", "/System/Applications/Utilities", "/System/Cryptexes/App/System/Applications", fm.homeDirectoryForCurrentUser.path + "/Applications"]
        for r in roots {
            for n in (try? fm.contentsOfDirectory(atPath: r)) ?? [] where n.hasSuffix(".app") {
                let p = r + "/" + n
                let info = Bundle(path: p)?.infoDictionary
                found[p] = GridApp(id: p, name: fm.displayName(atPath: p).replacingOccurrences(of: ".app", with: ""), category: info?["LSApplicationCategoryType"] as? String ?? "")
            }
        }
        apps = found
        // Apps that left disappear from the grid; new ones go to the end.
        var placed = Set<String>()
        slots = slots.compactMap { s in
            var s = s
            s.apps = s.apps.filter { found[$0] != nil && placed.insert($0).inserted }
            return s.apps.isEmpty ? nil : s
        }
        slots += found.values.filter { !placed.contains($0.id) }.sorted { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }.map { Slot(apps: [$0.id]) }
        loaded = true
        save()
        (query, page, picked, folder, editing) = ("", 0, 0, nil, false)
    }

    var shown: [Slot] {
        let visible = slots.compactMap { s -> Slot? in
            var s = s
            s.apps.removeAll { hidden.contains($0) }
            return s.apps.isEmpty ? nil : s
        }
        guard !query.isEmpty else { return visible }
        return visible.flatMap(\.apps).compactMap { apps[$0] }.filter { $0.name.localizedStandardContains(query) }
            // Names that start with what was typed come first.
            .sorted { ($0.name.lowercased().hasPrefix(query.lowercased()) ? 0 : 1, $0.name) < ($1.name.lowercased().hasPrefix(query.lowercased()) ? 0 : 1, $1.name) }
            .map { Slot(id: $0.id, apps: [$0.id]) }
    }

    func title(_ s: Slot) -> String { s.apps.count > 1 || !s.name.isEmpty ? (s.name.isEmpty ? "Folder" : s.name) : apps[s.apps[0]]?.name ?? "" }

    func join(_ from: String, onto: String) {
        guard from != onto, let a = slots.firstIndex(where: { $0.id == from }) else { return }
        let moved = slots.remove(at: a)
        guard let b = slots.firstIndex(where: { $0.id == onto }) else { return slots.insert(moved, at: a) }
        if slots[b].name.isEmpty {
            let c = (apps[slots[b].apps[0]]?.category ?? "").components(separatedBy: ".").last ?? ""
            slots[b].name = c.isEmpty ? "Folder" : c.replacingOccurrences(of: "-", with: " ").capitalized
        }
        slots[b].apps += moved.apps
    }
    func move(_ from: String, before: String) {
        guard from != before, let a = slots.firstIndex(where: { $0.id == from }) else { return }
        let s = slots.remove(at: a)
        slots.insert(s, at: slots.firstIndex { $0.id == before } ?? a)
    }
    func takeOut(_ app: String) {
        guard let i = slots.firstIndex(where: { $0.apps.contains(app) && ($0.apps.count > 1 || !$0.name.isEmpty) }) else { return }
        slots[i].apps.removeAll { $0 == app }
        if slots[i].apps.count == 1 { slots[i].name = "" }
        if slots[i].apps.isEmpty { slots.remove(at: i); folder = nil }
        slots.insert(Slot(apps: [app]), at: min(i + 1, slots.count))
    }
}

private final class GridWindow: NSPanel {
    override var canBecomeKey: Bool { true }
}

final class AppGrid {
    static let shared = AppGrid()
    var enabled = false { didSet { if !enabled { close() } } }
    private let model = GridModel()
    private var window: NSPanel?
    private var watch: [Any] = []
    private var swiped: CGFloat = 0
    private var perPage = 35, columns = 7
    /// The app that was in front, so it gets the keyboard back.
    private var before: NSRunningApplication?

    func toggle() { if window != nil { close() } else if enabled { open() } }

    private func open() {
        guard let screen = NSScreen.screens.first(where: { $0.frame.contains(NSEvent.mouseLocation) }) ?? NSScreen.main else { return }
        model.load()
        let w = GridWindow(contentRect: screen.frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        w.level = .init(Int(CGWindowLevelForKey(.popUpMenuWindow)))
        w.isOpaque = false
        w.backgroundColor = .clear
        w.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        w.isReleasedWhenClosed = false
        let side: CGFloat = model.large ? 176 : 148
        columns = max(4, Int((screen.frame.width - 200) / side))
        perPage = columns * max(3, Int((screen.frame.height - 330) / side))
        let blur = NSVisualEffectView()
        blur.material = .fullScreenUI
        blur.state = .active
        blur.appearance = NSAppearance(named: .darkAqua)
        let host = NSHostingView(rootView: GridView(model: model, columns: columns, perPage: perPage, side: side, launch: { [weak self] in self?.launch($0) }, close: { [weak self] in self?.close() }).environment(\.colorScheme, .dark))
        host.frame = blur.bounds
        host.autoresizingMask = [.width, .height]
        blur.addSubview(host)
        w.contentView = blur
        w.alphaValue = 0
        // A panel alone does not always get the keyboard, so Island comes to the front while this is open.
        before = NSWorkspace.shared.frontmostApplication
        NSApp.activate(ignoringOtherApps: true)
        w.makeKeyAndOrderFront(nil)
        NSAnimationContext.runAnimationGroup { $0.duration = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion ? 0 : 0.16; w.animator().alphaValue = 1 }
        window = w
        watch = [
            NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] e in self?.key(e) == true ? nil : e },
            NSEvent.addLocalMonitorForEvents(matching: .scrollWheel) { [weak self] e in self?.scroll(e); return e },
        ].compactMap { $0 }
    }

    func close(_ goBack: Bool = true) {
        if goBack, window != nil, NSApp.isActive { before?.activate() }
        before = nil
        watch.forEach(NSEvent.removeMonitor)
        watch = []
        window?.orderOut(nil)
        window = nil
    }

    private func launch(_ path: String) {
        close(false)
        NSWorkspace.shared.openApplication(at: URL(fileURLWithPath: path), configuration: .init())
    }

    private var pages: Int { max(1, Int((Double(model.shown.count) / Double(perPage)).rounded(.up))) }
    private func turn(_ by: Int) { model.page = min(pages - 1, max(0, model.page + by)); model.picked = model.page * perPage }

    private func key(_ e: NSEvent) -> Bool {
        guard e.window === window else { return false }
        // A note or a folder's name is being typed: only Escape is ours.
        let field = (window?.firstResponder as? NSTextView)?.isFieldEditor == false || model.folder != nil
        if Int(e.keyCode) == kVK_Escape {
            if model.folder != nil { model.folder = nil } else if !model.query.isEmpty { model.query = "" } else if model.editing { model.editing = false } else { close() }
            return true
        }
        if field { return false }
        let n = model.shown.count
        let step = { (by: Int) in self.model.picked = min(max(0, n - 1), max(0, self.model.picked + by)); self.model.page = self.model.picked / self.perPage }
        switch Int(e.keyCode) {
        case kVK_LeftArrow: e.modifierFlags.contains(.command) ? turn(-1) : step(-1)
        case kVK_RightArrow: e.modifierFlags.contains(.command) ? turn(1) : step(1)
        case kVK_UpArrow: step(-columns)
        case kVK_DownArrow: step(columns)
        case kVK_Return, kVK_ANSI_KeypadEnter:
            guard model.picked < n else { return true }
            let s = model.shown[model.picked]
            if s.apps.count > 1 { model.folder = s.id } else { launch(s.apps[0]) }
        default: return false
        }
        return true
    }

    private func scroll(_ e: NSEvent) {
        guard e.window === window, model.folder == nil, e.momentumPhase.isEmpty else { return }
        if e.phase == .began { swiped = 0 }
        guard swiped.isFinite else { return }
        swiped += abs(e.scrollingDeltaX) > abs(e.scrollingDeltaY) ? e.scrollingDeltaX : e.scrollingDeltaY
        if abs(swiped) > 60 { turn(swiped < 0 ? 1 : -1); swiped = e.phase.isEmpty ? 0 : .infinity }
    }
}

private struct GridView: View {
    @ObservedObject var model: GridModel
    let columns: Int, perPage: Int, side: CGFloat
    let launch: (String) -> Void, close: () -> Void
    @FocusState private var searching: Bool
    private var icon: CGFloat { side * 0.55 }

    var body: some View {
        let all = model.shown
        let pages = max(1, Int((Double(all.count) / Double(perPage)).rounded(.up)))
        let page = min(model.page, pages - 1)
        ZStack {
            Color.black.opacity(0.18).contentShape(Rectangle()).onTapGesture { if model.editing { model.editing = false } else { close() } }
                .contextMenu { menu }
            VStack(spacing: 22) {
                TextField("Search apps", text: $model.query).textFieldStyle(.plain).focused($searching).font(.title3)
                    .padding(.horizontal, 16).frame(width: 300, height: 36).background(Capsule().fill(.white.opacity(0.14)))
                if model.widgets && model.query.isEmpty && page == 0 { Widgets(model: model) }
                LazyVGrid(columns: Array(repeating: GridItem(.fixed(side)), count: columns), spacing: 14) {
                    ForEach(Array(all.enumerated().dropFirst(page * perPage).prefix(perPage)), id: \.element.id) { i, s in cell(s, i) }
                }
                Spacer(minLength: 0)
                HStack(spacing: 10) {
                    ForEach(0..<pages, id: \.self) { p in
                        Button { model.page = p } label: { Circle().fill(.white.opacity(p == page ? 0.95 : 0.35)).frame(width: 8, height: 8).padding(6) }.buttonStyle(.plain).accessibilityLabel("Page \(p + 1)")
                    }
                    if model.editing { Button("Done") { model.editing = false } }
                }
            }
            .padding(.top, 64).padding(.bottom, 40)
            if let id = model.folder, let i = model.slots.firstIndex(where: { $0.id == id }) { folder(i) }
        }
        .foregroundStyle(.white)
        .onAppear { searching = true }
    }

    @ViewBuilder private var menu: some View {
        Button(model.editing ? "Done editing" : "Move apps") { model.editing.toggle() }
        Toggle("Clock, calendar and note", isOn: $model.widgets)
        Toggle("Larger icons (next time)", isOn: $model.large)
        if !model.hidden.isEmpty { Button("Show \(model.hidden.count) hidden apps") { model.hidden = [] } }
    }

    private func cell(_ s: Slot, _ i: Int) -> some View {
        VStack(spacing: 7) {
            if s.apps.count > 1 || !s.name.isEmpty {
                LazyVGrid(columns: Array(repeating: GridItem(.fixed(icon * 0.24), spacing: 4), count: 3), spacing: 4) {
                    ForEach(s.apps.prefix(9), id: \.self) { image($0, icon * 0.24) }
                }.frame(width: icon * 0.94, height: icon * 0.94).background(RoundedRectangle(cornerRadius: icon * 0.22).fill(.white.opacity(0.2)))
            } else { image(s.apps[0], icon) }
            Text(model.title(s)).font(.callout).lineLimit(1).shadow(radius: 2)
        }
        .frame(width: side - 10, height: side - 16)
        .background(RoundedRectangle(cornerRadius: 18).fill(.white.opacity(i == model.picked ? 0.12 : 0)))
        .contentShape(Rectangle())
        .modifier(Wiggle(on: model.editing))
        .onTapGesture { if s.apps.count > 1 || !s.name.isEmpty { model.folder = s.id } else if !model.editing { launch(s.apps[0]) } }
        .draggable(s.id)
        .dropDestination(for: String.self) { ids, at in
            guard let from = ids.first, model.query.isEmpty else { return false }
            // The left edge means "put it before this one"; the middle makes a folder.
            if at.x < side * 0.28 || model.editing { model.move(from, before: s.id) } else { model.join(from, onto: s.id) }
            return true
        }
        .contextMenu {
            if s.apps.count == 1 {
                Button("Show in Finder") { close(); NSWorkspace.shared.selectFile(s.apps[0], inFileViewerRootedAtPath: "") }
                Button("Hide from this grid") { model.hidden.insert(s.apps[0]) }
            }
            menu
        }
        .accessibilityElement(children: .ignore).accessibilityLabel(model.title(s)).accessibilityAddTraits(.isButton)
    }

    private func image(_ path: String, _ size: CGFloat) -> some View { Image(nsImage: NSWorkspace.shared.icon(forFile: path)).resizable().frame(width: size, height: size) }

    private func folder(_ i: Int) -> some View {
        ZStack {
            Color.black.opacity(0.35).contentShape(Rectangle()).onTapGesture { model.folder = nil }
            VStack(spacing: 18) {
                TextField("Folder name", text: $model.slots[i].name).textFieldStyle(.plain).font(.title2.weight(.semibold)).multilineTextAlignment(.center).frame(width: 320)
                LazyVGrid(columns: Array(repeating: GridItem(.fixed(side)), count: min(5, max(3, model.slots[i].apps.count))), spacing: 12) {
                    ForEach(model.slots[i].apps, id: \.self) { a in
                        VStack(spacing: 7) { image(a, icon); Text(model.apps[a]?.name ?? "").font(.callout).lineLimit(1) }.frame(width: side - 10)
                            .contentShape(Rectangle()).onTapGesture { launch(a) }
                            .contextMenu { Button("Take out of the folder") { model.takeOut(a) } }
                            .accessibilityElement(children: .combine).accessibilityAddTraits(.isButton)
                    }
                }
            }.padding(30).background(RoundedRectangle(cornerRadius: 34).fill(.ultraThinMaterial)).fixedSize()
        }
    }
}

private struct Wiggle: ViewModifier {
    let on: Bool
    @Environment(\.accessibilityReduceMotion) private var still
    @ViewBuilder func body(content: Content) -> some View {
        if on && !still {
            TimelineView(.animation(minimumInterval: 1 / 30)) { t in content.rotationEffect(.degrees(1.3 * sin(t.date.timeIntervalSinceReferenceDate * 22))) }
        } else { content }
    }
}

private struct Widgets: View {
    @ObservedObject var model: GridModel
    var body: some View {
        HStack(spacing: 16) {
            TimelineView(.periodic(from: .now, by: 1)) { t in
                VStack(alignment: .leading) {
                    Text(t.date, format: .dateTime.hour().minute()).font(.system(size: 40, weight: .semibold)).monospacedDigit()
                    Text(t.date, format: .dateTime.weekday(.wide).month().day()).foregroundStyle(.white.opacity(0.75))
                }.frame(maxWidth: .infinity, alignment: .leading)
            }.modifier(Card())
            MonthView().modifier(Card())
            TextEditor(text: $model.note).scrollContentBackground(.hidden).font(.body).overlay(alignment: .topLeading) { if model.note.isEmpty { Text("Note").foregroundStyle(.white.opacity(0.5)).padding(.leading, 5).allowsHitTesting(false) } }.modifier(Card())
        }
    }
}
private struct Card: ViewModifier {
    func body(content: Content) -> some View { content.padding(14).frame(width: 250, height: 150).background(RoundedRectangle(cornerRadius: 24).fill(.white.opacity(0.12))) }
}
private struct MonthView: View {
    var body: some View {
        let cal = Calendar.current, now = Date()
        let first = cal.dateInterval(of: .month, for: now)!.start
        let days = cal.range(of: .day, in: .month, for: now)!.count
        let lead = (cal.component(.weekday, from: first) - cal.firstWeekday + 7) % 7
        let today = cal.component(.day, from: now)
        VStack(spacing: 4) {
            Text(now, format: .dateTime.month(.wide)).font(.caption.weight(.semibold))
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 0), count: 7), spacing: 2) {
                ForEach(0..<(lead + days), id: \.self) { i in
                    let d = i - lead + 1
                    Text(d > 0 ? "\(d)" : "").font(.system(size: 10)).monospacedDigit().frame(width: 17, height: 15).foregroundStyle(d == today ? .black : .white).background(Circle().fill(.white.opacity(d == today ? 1 : 0)))
                }
            }
        }
    }
}
