import Foundation

/// Hands offers to the line under the notch. They go to a private folder, and a click leaves a
/// request there. The Shipyard app speaks the same way, so the Rust side need not know which of the
/// two is sorting. Only one of them ever moves files. Nothing here leaves the Mac.
final class Notch {
    struct Offer: Codable, Equatable {
        let key: String
        let text: String
        let button: String
    }
    struct Offers: Codable {
        let pid: Int32
        let offers: [Offer]
    }
    struct Request: Codable {
        let action: String // "accept" or "undo"
        let key: String    // the offer's key, or where the file went
    }
    struct Answer: Codable {
        let ok: Bool
        let text: String
        /// What to send back to undo it.
        var undo: String?
    }

    private let folder: URL
    private var requests: URL { folder.appendingPathComponent("requests") }
    private var answers: URL { folder.appendingPathComponent("answers") }
    private var offersFile: URL { folder.appendingPathComponent("offers.json") }
    private var source: DispatchSourceFileSystemObject?
    private let fm = FileManager.default
    /// A request older than this was left while Island was busy or closed, and is not run late.
    private static let patience: TimeInterval = 15

    /// The line for an offer about a file that just arrived. nil for installers: those come up when
    /// an app is installed, not when a download ends.
    static func offer(for p: Proposal) -> Offer? {
        if p.app != nil { return nil }
        let file = p.file.lastPathComponent
        if let same = p.same { return Offer(key: p.key, text: "\(file) is the same as \(same.lastPathComponent)", button: "Trash it") }
        guard let name = p.name else { return nil }
        guard let folder = p.folder else { return Offer(key: p.key, text: "\(file) → \(name)", button: "Rename") }
        // Short, so both fit on the line: no file ending, and the kind of document without its year.
        let place = folder.deletingLastPathComponent().lastPathComponent
        return Offer(key: p.key, text: "\((name as NSString).deletingPathExtension) → \(place)", button: "File it")
    }

    init(folder: URL, queue: DispatchQueue, handle: @escaping (Request) -> Answer) {
        self.folder = folder
        for dir in [folder, requests, answers] {
            try? fm.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        }
        clear(requests)
        clear(answers)
        let descriptor = open(requests.path, O_EVTONLY)
        guard descriptor >= 0 else { return }
        let source = DispatchSource.makeFileSystemObjectSource(fileDescriptor: descriptor, eventMask: .write, queue: queue)
        source.setEventHandler { [weak self] in self?.run(handle) }
        source.setCancelHandler { close(descriptor) }
        source.resume()
        self.source = source
    }

    func publish(_ proposals: [Proposal]) {
        write(Offers(pid: getpid(), offers: proposals.compactMap(Notch.offer)), to: offersFile)
    }

    /// Called when Island quits, so nothing is offered that no one can carry out.
    func stop() {
        source?.cancel()
        // Shipyard may have just started and written its own.
        if let data = try? Data(contentsOf: offersFile), let now = try? JSONDecoder().decode(Offers.self, from: data), now.pid == getpid() { try? fm.removeItem(at: offersFile) }
    }

    private func run(_ handle: (Request) -> Answer) {
        for file in files(in: requests) where file.pathExtension == "json" {
            let made = (try? fm.attributesOfItem(atPath: file.path))?[.modificationDate] as? Date
            let data = try? Data(contentsOf: file)
            // Removed first, so one click can never run twice. If it cannot be removed, it is not run.
            guard (try? fm.removeItem(at: file)) != nil, let made, -made.timeIntervalSinceNow < Notch.patience,
                  let data, let request = try? JSONDecoder().decode(Request.self, from: data) else { continue }
            clear(answers, olderThan: 60)
            write(handle(request), to: answers.appendingPathComponent(file.lastPathComponent))
        }
    }

    private func files(in dir: URL) -> [URL] {
        (try? fm.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles])) ?? []
    }

    private func clear(_ dir: URL, olderThan age: TimeInterval = -1) {
        for file in files(in: dir) {
            let made = (try? fm.attributesOfItem(atPath: file.path))?[.modificationDate] as? Date ?? .distantPast
            if -made.timeIntervalSinceNow > age { try? fm.removeItem(at: file) }
        }
    }

    private func write<T: Encodable>(_ value: T, to file: URL) {
        guard let data = try? JSONEncoder().encode(value) else { return }
        try? data.write(to: file, options: .atomic)
        try? fm.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
    }
}
