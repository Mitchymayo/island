import Foundation
import UniformTypeIdentifiers

/// One thing Island offers to do with a file in Downloads: move an installer (`app` is set) or
/// an extra copy (`same` is set) to the Trash, or rename a document and perhaps move it to `folder`.
struct Proposal: Codable {
    let file: URL
    let key: String
    var app: String?
    var name: String?
    var folder: URL?
    /// A file with exactly the same contents, which stays, and its key when they were compared.
    var same: URL?
    var sameKey: String?
}

/// Something in Downloads that Island has no offer for.
struct Item {
    let file: URL
    let key: String
}

/// One finished move, kept so it can be put back.
struct Move: Codable {
    let from: String
    let to: String
    let trashed: Bool
    /// The file's size when it was moved, to tell it from another file that later takes its place.
    var size: Int?
}

struct ShipyardError: LocalizedError {
    let errorDescription: String?
    init(_ text: String) { errorDescription = text }
}

/// The folders Island works in, the scan, and the record of what it did. Paths can be
/// overridden so the whole thing can be tried on a scratch folder.
final class Yard {
    let downloads: URL
    let documents: URL
    let appFolders: [URL]
    let stateFile: URL
    private(set) var skipped: Set<String> = []
    private(set) var history: [Move] = []
    /// What the rules made of each file already read, so a file is only read once. Holds
    /// the proposed name, never the file's text.
    private var known: [String: Naming?] = [:]
    private var same = SameFiles()
    private var sameFile: URL { stateFile.deletingLastPathComponent().appendingPathComponent("same-cache.json") }
    private var cacheFile: URL { stateFile.deletingLastPathComponent().appendingPathComponent("read-cache.json") }
    private let fm = FileManager.default

    private struct Saved: Codable {
        var skipped: [String]
        var history: [Move]
    }

    init(downloads: URL, documents: URL, appFolders: [URL], stateFile: URL) {
        self.downloads = downloads
        self.documents = documents
        self.appFolders = appFolders
        self.stateFile = stateFile
        if let data = try? Data(contentsOf: stateFile), let saved = try? JSONDecoder().decode(Saved.self, from: data) {
            skipped = Set(saved.skipped)
            history = saved.history
        }
        if let data = try? Data(contentsOf: cacheFile), let cached = try? JSONDecoder().decode([String: Naming?].self, from: data) {
            known = cached
        }
        if let data = try? Data(contentsOf: sameFile), let cached = try? JSONDecoder().decode([String: String].self, from: data) {
            same.digests = cached
        }
    }

    /// The record sits where the Shipyard app kept it, so its undo list carries over and back.
    static func standard() -> Yard {
        let home = FileManager.default.homeDirectoryForCurrentUser
        return Yard(downloads: home.appendingPathComponent("Downloads"),
                    documents: home.appendingPathComponent("Documents"),
                    appFolders: [URL(fileURLWithPath: "/Applications"), home.appendingPathComponent("Applications")],
                    stateFile: home.appendingPathComponent("Library/Application Support/Shipyard/state.json"))
    }

    private func save() {
        try? fm.createDirectory(at: stateFile.deletingLastPathComponent(), withIntermediateDirectories: true)
        // Skips for files that are gone are dropped, so the list cannot grow without end.
        let live = skipped.filter { fm.fileExists(atPath: $0.components(separatedBy: "|").dropLast(2).joined(separator: "|")) }
        skipped = live
        if let data = try? JSONEncoder().encode(Saved(skipped: live.sorted(), history: history)) {
            try? data.write(to: stateFile, options: .atomic)
        }
    }

    /// Installed apps by name, with when each was last installed or updated.
    var installedApps: [String: Date] {
        var out: [String: Date] = [:]
        for folder in appFolders {
            for name in (try? fm.contentsOfDirectory(atPath: folder.path)) ?? [] where name.hasSuffix(".app") {
                let changed = (try? fm.attributesOfItem(atPath: folder.appendingPathComponent(name).path))?[.modificationDate] as? Date
                out[String(name.dropLast(4))] = changed ?? .distantPast
            }
        }
        return out
    }

    /// Identifies one version of one file: its path, when it last changed and its size.
    static func key(for file: URL) -> String? {
        // A URL remembers what it read before, which would hide that the file was replaced.
        var file = file
        file.removeAllCachedResourceValues()
        guard let v = try? file.resourceValues(forKeys: [.contentModificationDateKey, .fileSizeKey]),
              let modified = v.contentModificationDate else { return nil }
        return "\(file.path)|\(Int(modified.timeIntervalSince1970))|\(v.fileSize ?? 0)"
    }

    /// Endings browsers give a download that is still arriving.
    private static let unfinished: Set<String> = ["crdownload", "download", "part", "partial", "tmp"]

    /// Files and folders in Downloads that are not in `offers`, newest arrival first. Downloads
    /// that are still arriving are left out, so one cannot be thrown away halfway.
    func others(than offers: [Proposal]) -> [Item] {
        let offered = Set(offers.map(\.file.lastPathComponent))
        let files = (try? fm.contentsOfDirectory(at: downloads, includingPropertiesForKeys: [.addedToDirectoryDateKey, .contentModificationDateKey],
                                                 options: [.skipsHiddenFiles])) ?? []
        return files.compactMap { file -> (item: Item, date: Date)? in
            guard !offered.contains(file.lastPathComponent), !Yard.unfinished.contains(file.pathExtension.lowercased()),
                  let key = Yard.key(for: file) else { return nil }
            let v = try? file.resourceValues(forKeys: [.addedToDirectoryDateKey, .contentModificationDateKey])
            return (Item(file: file, key: key), v?.addedToDirectoryDate ?? v?.contentModificationDate ?? .distantPast)
        }.sorted { $0.date > $1.date }.map(\.item)
    }

    /// Files Island moved out of Downloads lately that are still where it put them, so a second
    /// download of something already filed is noticed too.
    private func filed() -> [SameFiles.File] {
        history.filter { !$0.trashed }.compactMap { move in
            let file = URL(fileURLWithPath: move.to)
            guard file.deletingLastPathComponent().standardizedFileURL != downloads.standardizedFileURL,
                  let v = try? file.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]), v.isRegularFile == true,
                  let key = Yard.key(for: file) else { return nil }
            return SameFiles.File(url: file, key: key, size: v.fileSize ?? 0, arrived: .distantPast, filed: true)
        }
    }

    /// Extra copies among the files that have finished arriving, by key.
    private func extraCopies(in files: [URL], now: Date) -> [String: SameFiles.File] {
        let arrived = files.compactMap { file -> SameFiles.File? in
            guard !Yard.unfinished.contains(file.pathExtension.lowercased()),
                  let v = try? file.resourceValues(forKeys: [.isRegularFileKey, .contentModificationDateKey, .fileSizeKey, .creationDateKey]),
                  v.isRegularFile == true, let modified = v.contentModificationDate, now.timeIntervalSince(modified) >= 4,
                  let key = Yard.key(for: file) else { return nil }
            return SameFiles.File(url: file, key: key, size: v.fileSize ?? 0, arrived: v.creationDate ?? modified)
        }
        let before = same.digests
        let extras = same.extras(in: arrived + filed())
        if same.digests != before, let data = try? JSONEncoder().encode(same.digests) {
            try? fm.createDirectory(at: sameFile.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? data.write(to: sameFile, options: .atomic)
        }
        return extras
    }

    /// False when macOS does not let this app look into Downloads.
    var canLook: Bool { (try? fm.contentsOfDirectory(atPath: downloads.path)) != nil }

    /// Every file in Downloads that Island has an offer for, extra copies first. `settled` is false when a
    /// file was still being written, so the caller knows to look again shortly.
    func scan(now: Date = Date()) -> (proposals: [Proposal], settled: Bool) {
        let keys: [URLResourceKey] = [.isRegularFileKey, .contentModificationDateKey, .fileSizeKey, .creationDateKey]
        guard let files = try? fm.contentsOfDirectory(at: downloads, includingPropertiesForKeys: keys, options: [.skipsHiddenFiles]) else {
            return ([], true)
        }
        let apps = installedApps
        var settled = true
        let extras = extraCopies(in: files, now: now)
        var copies: [Proposal] = []
        var out: [Proposal] = []
        var seen: Set<String> = []
        var learned = false
        for file in files.sorted(by: { $0.lastPathComponent.localizedStandardCompare($1.lastPathComponent) == .orderedAscending }) {
            guard let v = try? file.resourceValues(forKeys: Set(keys)), v.isRegularFile == true else { continue }
            let ext = file.pathExtension.lowercased()
            if Yard.unfinished.contains(ext) { settled = false; continue }
            let modified = v.contentModificationDate ?? now
            if now.timeIntervalSince(modified) < 4 { settled = false; continue }
            guard let key = Yard.key(for: file) else { continue }
            seen.insert(key)
            if skipped.contains(key) { continue }

            let app = Installers.installedApp(forInstaller: file.lastPathComponent, apps: Array(apps.keys))
            // Only when the app was installed after this file arrived. An installer that
            // is newer than the app is an update still waiting to be run.
            if let app, let installed = apps[app], installed > (v.creationDate ?? modified) {
                out.append(Proposal(file: file, key: key, app: app))
                continue
            }
            if let first = extras[key] {
                copies.append(Proposal(file: file, key: key, same: first.url, sameKey: first.key))
                continue
            }
            if app != nil { continue }
            guard Extract.canRead(file) else { continue }
            let naming: Naming?
            if let cached = known[key] { naming = cached } else {
                let day = Calendar.current.dateComponents([.year, .month, .day], from: v.creationDate ?? modified)
                naming = Rules.propose(fileName: file.lastPathComponent, text: Extract.text(of: file),
                                       fileDate: (day.year ?? 2000, day.month ?? 1, day.day ?? 1))
                known[key] = naming
                learned = true
            }
            guard let naming else { continue }
            let folder = naming.folder.map { documents.appendingPathComponent($0).appendingPathComponent(String(naming.year)) }
            if folder == nil && naming.name == file.lastPathComponent { continue }
            out.append(Proposal(file: file, key: key, name: naming.name, folder: folder))
        }
        // A copy is not offered while the file it matches is itself on its way to the Trash, so two
        // clicks can never remove both.
        let leaving = Set(out.filter { $0.app != nil }.map(\.key))
        copies.removeAll { leaving.contains($0.sameKey ?? "") }
        let before = known.count
        known = known.filter { seen.contains($0.key) }
        if learned || known.count != before, let data = try? JSONEncoder().encode(known) {
            try? fm.createDirectory(at: cacheFile.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? data.write(to: cacheFile, options: .atomic)
        }
        return (copies + out, settled)
    }

    /// A path in `folder` that is free: "name.pdf", then "name 2.pdf", and so on.
    private func free(_ name: String, in folder: URL) -> URL {
        let stem = (name as NSString).deletingPathExtension
        let ext = (name as NSString).pathExtension
        var candidate = folder.appendingPathComponent(name)
        var n = 2
        while fm.fileExists(atPath: candidate.path) {
            candidate = folder.appendingPathComponent(ext.isEmpty ? "\(stem) \(n)" : "\(stem) \(n).\(ext)")
            n += 1
        }
        return candidate
    }

    /// Does what the proposal offers and records it. Returns where the file went.
    @discardableResult
    func accept(_ p: Proposal) throws -> URL {
        guard fm.fileExists(atPath: p.file.path) else { throw ShipyardError("\(p.file.lastPathComponent) is no longer in Downloads.") }
        // The offer was made for one version of the file. If it has been replaced since,
        // the name and folder no longer describe it.
        guard Yard.key(for: p.file) == p.key else {
            throw ShipyardError("\(p.file.lastPathComponent) has changed since Island read it. It will be read again.")
        }
        // An extra copy only goes while the file it matches is still there, unchanged.
        if let same = p.same, Yard.key(for: same) == nil || Yard.key(for: same) != p.sameKey {
            throw ShipyardError("\(same.lastPathComponent) has been moved or changed, so \(p.file.lastPathComponent) stays. It will be checked again.")
        }
        let size = (try? p.file.resourceValues(forKeys: [.fileSizeKey]))?.fileSize
        let to: URL
        var trashed = false
        if p.app != nil || p.same != nil {
            to = try moveToTrash(p.file)
            trashed = true
        } else {
            let dir = p.folder ?? p.file.deletingLastPathComponent()
            try fm.createDirectory(at: dir, withIntermediateDirectories: true)
            to = free(p.name ?? p.file.lastPathComponent, in: dir)
            try fm.moveItem(at: p.file, to: to)
        }
        record(Move(from: p.file.path, to: to.path, trashed: trashed, size: size))
        return to
    }

    /// Moves something Island has no offer for to the Trash. Returns where it went.
    @discardableResult
    func trash(_ item: Item) throws -> URL {
        try check(item)
        let size = (try? item.file.resourceValues(forKeys: [.fileSizeKey]))?.fileSize
        let to = try moveToTrash(item.file)
        record(Move(from: item.file.path, to: to.path, trashed: true, size: size))
        return to
    }

    /// Where a file goes when it is kept: by its kind, into the folder beside Documents. nil for
    /// kinds with no clear home, such as archives, installers and folders.
    func home(for item: Item) -> URL? {
        let v = try? item.file.resourceValues(forKeys: [.contentTypeKey, .isRegularFileKey])
        guard v?.isRegularFile == true, let type = v?.contentType else { return nil }
        let base = documents.deletingLastPathComponent()
        func isAny(_ kinds: [UTType]) -> Bool { kinds.contains { type.conforms(to: $0) } }
        if isAny([.archive, .diskImage, .sourceCode, .executable]) { return nil }
        if isAny([.movie, .video]) {
            // macOS makes Movies; some people keep a Videos folder of their own and mean that one.
            let videos = base.appendingPathComponent("Videos")
            return fm.fileExists(atPath: videos.path) ? videos : base.appendingPathComponent("Movies")
        }
        if isAny([.audio]) { return base.appendingPathComponent("Music") }
        if isAny([.image]) { return base.appendingPathComponent("Pictures") }
        if isAny([.pdf, .text, .compositeContent, .spreadsheet, .presentation, .epub]) { return documents }
        return nil
    }

    /// Keeps something Island has no offer for: moves it, under its own name, to the folder for
    /// its kind. Returns where it went.
    @discardableResult
    func keep(_ item: Item) throws -> URL {
        try check(item)
        guard let folder = home(for: item) else { throw ShipyardError("Island does not know where \(item.file.lastPathComponent) belongs.") }
        let size = (try? item.file.resourceValues(forKeys: [.fileSizeKey]))?.fileSize
        try fm.createDirectory(at: folder, withIntermediateDirectories: true)
        let to = free(item.file.lastPathComponent, in: folder)
        try fm.moveItem(at: item.file, to: to)
        record(Move(from: item.file.path, to: to.path, trashed: false, size: size))
        return to
    }

    private func check(_ item: Item) throws {
        guard fm.fileExists(atPath: item.file.path) else { throw ShipyardError("\(item.file.lastPathComponent) is no longer in Downloads.") }
        // The panel may have been open while another file took this name.
        guard Yard.key(for: item.file) == item.key else {
            throw ShipyardError("\(item.file.lastPathComponent) has changed since the list was made. Look again before moving it.")
        }
    }

    private func moveToTrash(_ file: URL) throws -> URL {
        var result: NSURL?
        try fm.trashItem(at: file, resultingItemURL: &result)
        guard let landed = result as URL? else { throw ShipyardError("The Trash did not report where the file went.") }
        return landed
    }

    private func record(_ move: Move) {
        history.insert(move, at: 0)
        history = Array(history.prefix(20))
        save()
    }

    /// Drops moves that can no longer be undone because the file is gone: deleted, moved
    /// away, or lost when the Trash was emptied. Something deleted for good never stays in
    /// the list.
    func pruneHistory() {
        let live = history.filter { fm.fileExists(atPath: $0.to) }
        guard live.count != history.count else { return }
        history = live
        save()
    }

    /// Leaves the file alone and stops offering it, until the file changes.
    func skip(_ p: Proposal) {
        skipped.insert(p.key)
        save()
    }

    /// Puts a moved file back where it was, under its old name, or "name 2" if another
    /// file has taken that name since. Returns where it went.
    @discardableResult
    func undo(_ move: Move) throws -> URL {
        let to = URL(fileURLWithPath: move.to)
        let from = URL(fileURLWithPath: move.from)
        let sizeNow = (try? to.resourceValues(forKeys: [.fileSizeKey]))?.fileSize
        guard fm.fileExists(atPath: to.path), move.size == nil || move.size == sizeNow else {
            history.removeAll { $0.to == move.to }
            save()
            throw ShipyardError("\(to.lastPathComponent) has been moved, changed or deleted since, so it cannot be put back.")
        }
        try fm.createDirectory(at: from.deletingLastPathComponent(), withIntermediateDirectories: true)
        let back = free(from.lastPathComponent, in: from.deletingLastPathComponent())
        try fm.moveItem(at: to, to: back)
        history.removeAll { $0.to == move.to }
        // The same offer comes back on the next scan; that is the point of undo.
        save()
        return back
    }
}
