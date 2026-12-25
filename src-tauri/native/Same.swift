import CryptoKit
import Foundation

/// Finds files with exactly the same contents. Names never count: "report (1).pdf" is only an
/// extra copy when every byte matches.
struct SameFiles {
    struct File {
        let url: URL
        let key: String
        let size: Int
        let arrived: Date
        /// Filed earlier by Island. It is always the copy that stays.
        var filed = false
    }

    /// Contents already worked out, by file key, so a large file is only read once.
    var digests: [String: String] = [:]

    /// Reading stops after this long, so huge files can never hold up the rest of a scan. What was
    /// read is kept, and the next scan goes on from there.
    var patience: TimeInterval = 30
    private var deadline = Date.distantFuture

    init() {}

    /// For each extra copy, by key, the file it is the same as. One copy of every set is never
    /// in the answer: the filed one, else the one that arrived first, else the shorter name.
    mutating func extras(in files: [File]) -> [String: File] {
        deadline = Date().addingTimeInterval(patience)
        var out: [String: File] = [:]
        var used: Set<String> = []
        for (size, group) in Dictionary(grouping: files, by: \.size) where size > 0 && group.count > 1 {
            var sets: [String: [File]] = [:]
            for file in group {
                guard let digest = digest(of: file) else { continue }
                used.insert(file.key)
                sets[digest, default: []].append(file)
            }
            for same in sets.values where same.count > 1 {
                let ordered = same.sorted(by: SameFiles.staysBefore)
                for extra in ordered.dropFirst() where !extra.filed { out[extra.key] = ordered[0] }
            }
        }
        digests = digests.filter { used.contains($0.key) }
        return out
    }

    private static func staysBefore(_ a: File, _ b: File) -> Bool {
        if a.filed != b.filed { return a.filed }
        // Whole seconds: a copy made in Finder keeps the first file's date, give or take rounding.
        let (x, y) = (Int(a.arrived.timeIntervalSince1970), Int(b.arrived.timeIntervalSince1970))
        if x != y { return x < y }
        let (m, n) = (a.url.lastPathComponent, b.url.lastPathComponent)
        return m.count != n.count ? m.count < n.count : m < n
    }

    private mutating func digest(of file: File) -> String? {
        if let known = digests[file.key] { return known }
        guard SameFiles.isOnThisMac(file.url), let handle = try? FileHandle(forReadingFrom: file.url) else { return nil }
        defer { try? handle.close() }
        var hash = SHA256()
        do {
            while try autoreleasepool(invoking: {
                guard Date() < deadline else { throw CancellationError() }
                guard let part = try handle.read(upToCount: 1 << 20), !part.isEmpty else { return false }
                hash.update(data: part)
                return true
            }) {}
        } catch { return nil }
        // It may have been written to while it was being read.
        guard Yard.key(for: file.url) == file.key else { return nil }
        let text = hash.finalize().map { String(format: "%02x", $0) }.joined()
        digests[file.key] = text
        return text
    }

    /// False for a file iCloud keeps online only: reading it would download it.
    private static func isOnThisMac(_ file: URL) -> Bool {
        var info = stat()
        return lstat(file.path, &info) == 0 && info.st_flags & UInt32(SF_DATALESS) == 0
    }
}
