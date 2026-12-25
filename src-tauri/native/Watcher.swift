import Foundation

/// Calls back shortly after anything in a folder changes.
final class Watcher {
    private var source: DispatchSourceFileSystemObject?
    private var pending: DispatchWorkItem?
    private let onChange: () -> Void
    private let queue: DispatchQueue

    init?(folder: URL, queue: DispatchQueue, onChange: @escaping () -> Void) {
        self.onChange = onChange
        self.queue = queue
        let fd = open(folder.path, O_EVTONLY)
        guard fd >= 0 else { return nil }
        let source = DispatchSource.makeFileSystemObjectSource(fileDescriptor: fd, eventMask: [.write, .rename, .delete], queue: queue)
        source.setEventHandler { [weak self] in self?.soon(5) }
        source.setCancelHandler { close(fd) }
        source.resume()
        self.source = source
    }

    /// Waits for the folder to go quiet, so a file is not read while a browser is still
    /// writing or renaming it.
    func soon(_ seconds: Double) {
        pending?.cancel()
        let work = DispatchWorkItem { [weak self] in self?.onChange() }
        pending = work
        queue.asyncAfter(deadline: .now() + seconds, execute: work)
    }

    deinit { source?.cancel() }
}
