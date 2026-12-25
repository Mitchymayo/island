// Keeps Downloads in order: a clear name and a folder for each document, extra copies and finished
// installers to the Trash. Nothing moves without a click. This was the Shipyard app; Rules, Extract,
// Same, Yard, Notch and Watcher came from there. While that app is open, it does the work instead.
import AppKit

final class YardDesk {
    static let shared = YardDesk()
    private static let shipyard = "com.mitchell.shipyard"
    /// Everything below belongs to this queue. Moving a file can wait on a permission question, and
    /// that must not freeze the panel.
    let queue = DispatchQueue(label: "island.yard", qos: .userInitiated)
    private let reader = DispatchQueue(label: "island.yard.read", qos: .utility)

    private struct Other: Codable { let file: URL; let key: String; let keep: String? }
    private struct Found: Codable { let proposals: [Proposal]; let settled: Bool; let others: [Other]; let total: Int; let denied: Bool }
    private static let shown = 5

    private var wanted = false
    private var yard: Yard?
    private var found: Found?
    private var failed = false
    private var notch: Notch?
    private var watcher: Watcher?
    private var timer: DispatchSourceTimer?
    private var scanning = false, again = false
    private var watch: NSKeyValueObservation?

    func start() {
        // macOS sends no launch message for a menu bar app, so this follows the list of running apps.
        watch = NSWorkspace.shared.observe(\.runningApplications) { [weak self] _, _ in self?.queue.async { self?.apply() } }
    }

    func enable(_ on: Bool) {
        wanted = on
        apply()
    }

    private var shipyardRuns: Bool { !NSRunningApplication.runningApplications(withBundleIdentifier: Self.shipyard).isEmpty }

    private func apply() {
        // Two at a time would overwrite each other's undo list.
        let on = wanted && !shipyardRuns
        guard on != (yard != nil) else { return }
        guard on else {
            notch?.stop()
            timer?.cancel()
            (yard, notch, watcher, timer, found, failed) = (nil, nil, nil, nil, nil, false)
            return
        }
        let yard = Yard.standard()
        self.yard = yard
        notch = Notch(folder: yard.stateFile.deletingLastPathComponent().appendingPathComponent("notch"), queue: queue) { [weak self] in
            self?.answer($0) ?? Notch.Answer(ok: false, text: "Island is closing.")
        }
        // A slow second look, in case the folder watcher misses something.
        let timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now() + 600, repeating: 600)
        timer.setEventHandler { [weak self] in self?.rescan() }
        timer.resume()
        self.timer = timer
        rescan()
    }

    /// Asks the Shipyard app to quit. Island starts sorting once it is gone.
    func takeOver() { NSRunningApplication.runningApplications(withBundleIdentifier: Self.shipyard).forEach { $0.terminate() } }

    // MARK: - Looking

    /// Run by the helper: reads the files, prints what it found and ends, so the text-reading
    /// frameworks never stay loaded in Island.
    static func helper() {
        let yard = Yard.standard()
        let look = yard.canLook
        let scan = look ? yard.scan() : ([], true)
        let others = look ? yard.others(than: scan.0) : []
        let found = Found(proposals: scan.0, settled: scan.1,
                          others: others.prefix(shown).map { Other(file: $0.file, key: $0.key, keep: yard.home(for: $0)?.lastPathComponent) },
                          total: scan.0.count + others.count, denied: !look)
        FileHandle.standardOutput.write((try? JSONEncoder().encode(found)) ?? Data())
    }

    private func rescan() {
        guard yard != nil else { return }
        if scanning { again = true; return }
        scanning = true
        reader.async {
            let result = Self.runHelper()
            self.queue.async {
                self.scanning = false
                guard let yard = self.yard else { self.again = false; return }
                self.failed = result == nil
                // A scan that failed keeps the last good list, so a crash never reads as "tidy".
                if let result {
                    self.found = result
                    self.notch?.publish(result.proposals)
                    if self.watcher == nil, !result.denied { self.watcher = Watcher(folder: yard.downloads, queue: self.queue) { [weak self] in self?.rescan() } }
                }
                if self.again { self.again = false; self.rescan() } else if result?.settled == false { self.watcher?.soon(5) }
            }
        }
    }

    private static func runHelper() -> Found? {
        let helper = Process()
        helper.executableURL = Bundle.main.executableURL
        helper.arguments = ["--yard-scan"]
        let out = Pipe()
        helper.standardOutput = out
        helper.standardError = FileHandle.nullDevice
        guard (try? helper.run()) != nil else { return nil }
        // A file that stalls the reader must not stop every later scan.
        DispatchQueue.global().asyncAfter(deadline: .now() + 90) { if helper.isRunning { helper.terminate() } }
        let data = out.fileHandleForReading.readDataToEndOfFile()
        helper.waitUntilExit()
        return try? JSONDecoder().decode(Found.self, from: data)
    }

    // MARK: - What the panel shows and does

    func list() -> Json {
        guard let yard else { return ["mode": shipyardRuns ? "shipyard" : "off"] }
        yard.pruneHistory()
        let home = NSHomeDirectory()
        let offers = (found?.proposals ?? []).map { p -> [String] in
            if let o = Notch.offer(for: p) {
                let to = (p.folder ?? yard.downloads).appendingPathComponent(p.name ?? p.file.lastPathComponent).path.replacingOccurrences(of: home, with: "~")
                return [o.key, o.text, o.button, p.same == nil ? "\(p.file.lastPathComponent) becomes \(to)" : "Kept: \(p.same!.path.replacingOccurrences(of: home, with: "~"))"]
            }
            return [p.key, "\(p.file.lastPathComponent): \(p.app ?? "the app") is installed", "Trash it", "The app is in Applications, so the installer is no longer needed."]
        }
        return ["mode": "own", "ready": found != nil, "denied": found?.denied ?? false, "failed": failed, "total": found?.total ?? 0, "offers": offers,
                "others": (found?.others ?? []).map { ["key": $0.key, "name": $0.file.lastPathComponent, "keep": $0.keep ?? ""] },
                "undo": yard.history.prefix(3).map { ["key": $0.to, "name": URL(fileURLWithPath: $0.to).lastPathComponent, "trashed": $0.trashed] as Json }]
    }

    /// Does one thing the user clicked. Gives the line to show, and what to send back to undo it.
    func act(_ action: String, _ key: String) throws -> Json {
        guard let yard else { throw Fail("Sorting is off.") }
        if action == "scan" { rescan(); return ["text": "Looking…"] }
        defer { rescan() }
        do {
            switch action {
            case "accept", "skip":
                guard let p = found?.proposals.first(where: { $0.key == key }) else { throw Fail("That file is no longer waiting to be sorted.") }
                if action == "skip" { yard.skip(p); drop(key); return ["text": "Skipped until the file changes"] }
                let to = try yard.accept(p)
                drop(key)
                let done = p.same != nil || p.app != nil ? "Moved to the Trash" : p.folder == nil ? "Renamed" : "Filed in \(to.deletingLastPathComponent().pathComponents.suffix(2).joined(separator: "/"))"
                return ["text": done, "undo": to.path]
            case "keep", "trash", "show":
                guard let o = found?.others.first(where: { $0.key == key }) else { throw Fail("That file is no longer in the list.") }
                if action == "show" { DispatchQueue.main.async { NSWorkspace.shared.activateFileViewerSelecting([o.file]) }; return ["text": ""] }
                let item = Item(file: o.file, key: o.key)
                let to = action == "keep" ? try yard.keep(item) : try yard.trash(item)
                drop(key)
                return ["text": action == "keep" ? "Kept in \(to.deletingLastPathComponent().lastPathComponent)" : "Moved to the Trash", "undo": to.path]
            case "undo":
                guard let move = yard.history.first(where: { $0.to == key }) else { throw Fail("That can no longer be undone.") }
                try yard.undo(move)
                return ["text": "Back in Downloads"]
            default: throw Fail("Unknown request.")
            }
        } catch let e as Fail { throw e } catch { throw Fail(error.localizedDescription) }
    }

    /// Gone from the list at once, without waiting for the next scan.
    private func drop(_ key: String) {
        guard let f = found else { return }
        found = Found(proposals: f.proposals.filter { $0.key != key }, settled: f.settled, others: f.others.filter { $0.key != key }, total: max(0, f.total - 1), denied: f.denied)
        notch?.publish(found!.proposals)
    }

    /// A click on the line under the notch.
    private func answer(_ r: Notch.Request) -> Notch.Answer {
        guard r.action == "accept" || r.action == "undo" else { return Notch.Answer(ok: false, text: "Unknown request.") }
        do {
            let done = try act(r.action, r.key)
            return Notch.Answer(ok: true, text: done["text"] as? String ?? "", undo: done["undo"] as? String)
        } catch let e as Fail { return Notch.Answer(ok: false, text: e.text) } catch { return Notch.Answer(ok: false, text: error.localizedDescription) }
    }
}

@_cdecl("isl_yard_scan")
public func islYardScan() { YardDesk.helper() }
