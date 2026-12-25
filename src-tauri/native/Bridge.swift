// The parts of Island that lean on Apple's Swift frameworks: clipboard, sound per app, calls,
// notifications, dictation, the app grid and the menu bar panel. Rust talks to them through
// two C calls: isl_start hands over a function for events, isl_call runs one command. Both
// sides pass JSON text.
import AppKit
import Foundation

typealias Json = [String: Any]
private var sink: (@convention(c) (UnsafePointer<CChar>, UnsafePointer<CChar>) -> Void)?

/// Tells the Rust side that something happened.
func send(_ name: String, _ body: Json = [:]) {
    guard let sink, let data = try? JSONSerialization.data(withJSONObject: body), let text = String(data: data, encoding: .utf8) else { return }
    name.withCString { n in text.withCString { t in sink(n, t) } }
}

struct Fail: Error { let text: String; init(_ text: String) { self.text = text } }

@_cdecl("isl_start")
public func islStart(_ callback: @escaping @convention(c) (UnsafePointer<CChar>, UnsafePointer<CChar>) -> Void) {
    sink = callback
    DispatchQueue.main.async {
        Clipboard.shared.start()
        Power.shared.start()
        Sound.shared.start()
        Windows.shared.start()
        YardDesk.shared.start()
    }
}

@_cdecl("isl_call")
public func islCall(_ name: UnsafePointer<CChar>, _ args: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>? {
    let cmd = String(cString: name)
    let input = (try? JSONSerialization.jsonObject(with: Data(String(cString: args).utf8))) as? Json ?? [:]
    var reply: Json = [:]
    let work = {
        do { reply = ["ok": try run(cmd, input) ?? NSNull()] } catch let e as Fail { reply = ["error": e.text] } catch { reply = ["error": error.localizedDescription] }
    }
    // Everything here belongs to the main thread, except sorting downloads, which has its own.
    if cmd.hasPrefix("yard.") { YardDesk.shared.queue.sync(execute: work) } else if Thread.isMainThread { work() } else { DispatchQueue.main.sync(execute: work) }
    guard let data = try? JSONSerialization.data(withJSONObject: reply), let text = String(data: data, encoding: .utf8) else { return nil }
    return strdup(text)
}

@_cdecl("isl_free")
public func islFree(_ p: UnsafeMutablePointer<CChar>?) { free(p) }

private func run(_ cmd: String, _ a: Json) throws -> Any? {
    let on = a["on"] as? Bool ?? false
    let id = (a["id"] as? NSNumber)?.intValue ?? 0
    switch cmd {
    case "clip.list": return Clipboard.shared.list()
    case "clip.copy": try Clipboard.shared.copy(id)
    case "clip.pin": Clipboard.shared.pin(id)
    case "clip.remove": Clipboard.shared.remove(id)
    case "clip.clear": Clipboard.shared.clear()
    case "clip.text": return Clipboard.shared.newestText()
    case "clip.paste_files": return try Clipboard.shared.filesNow()
    case "sound.apps": return Sound.shared.apps()
    case "sound.set": try Sound.shared.set(bundle: a["bundle"] as? String ?? "", level: (a["level"] as? NSNumber)?.floatValue ?? 1)
    case "sound.mac": return Sound.shared.mac()
    case "sound.set_mac": Sound.shared.setMac((a["level"] as? NSNumber)?.floatValue ?? 0)
    case "mic.mute": return Sound.shared.muteMic(on)
    case "mic.state": return Sound.shared.micState()
    case "snap": try Windows.shared.snap(a["action"] as? String ?? "")
    case "yard.enable": YardDesk.shared.enable(on)
    case "yard.takeover": YardDesk.shared.takeOver()
    case "yard.list": return YardDesk.shared.list()
    case "yard.do": return try YardDesk.shared.act(a["action"] as? String ?? "", a["key"] as? String ?? "")
    case "snap.enable": try Windows.shared.enable(keys: a["keys"] as? Bool ?? false, drag: a["drag"] as? Bool ?? false, restore: a["restore"] as? Bool ?? false, ask: a["ask"] as? Bool ?? false)
    case "snap.groups": return Windows.shared.suggested()
    case "snap.arrange": try Windows.shared.arrange(id, title: a["title"] as? String ?? "")
    case "snap.back": WindowGroups.putBack()
    case "screen.covered":
        let n = { (k: String) in (a[k] as? NSNumber)?.doubleValue ?? 0 }
        return Windows.covered(x: n("x"), y: n("y"), w: n("w"), h: n("h"))
    case "bright.get": return Bright.get() ?? NSNull()
    case "bright.set": Bright.set((a["level"] as? NSNumber)?.floatValue ?? 0.5)
    case "airdrop": try airdrop(a["paths"] as? [String] ?? [])
    case "camera.effects": openCameraEffects()
    case "app.open": openApp(a["bundle"] as? String ?? "")
    case "notify.enable": return try Notices.shared.enable(on)
    case "notify.open": Notices.shared.open(id)
    case "dictate.enable": return try Dictation.shared.enable(on, key: a["key"] as? String ?? "fn")
    case "grid.toggle": AppGrid.shared.toggle()
    case "grid.enable": AppGrid.shared.enabled = on
    case "menu.enable": MenuPanel.shared.enable(on)
    case "menu.update": MenuPanel.shared.update(a)
    default: throw Fail("Unknown command.")
    }
    return nil
}

func airdrop(_ paths: [String]) throws {
    let files = paths.map { URL(fileURLWithPath: $0) }.filter { FileManager.default.fileExists(atPath: $0.path) }
    guard !files.isEmpty, let service = NSSharingService(named: .sendViaAirDrop), service.canPerform(withItems: files) else { throw Fail("AirDrop can't send that.") }
    NSApp.activate(ignoringOtherApps: true)
    service.perform(withItems: files)
}

func openApp(_ bundle: String) {
    guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundle) else { return }
    NSWorkspace.shared.openApplication(at: url, configuration: .init())
}

/// macOS shows Portrait, Studio Light and backgrounds in its own panel.
func openCameraEffects() { AVCaptureEffects.show() }

/// A small PNG as text the page can show directly.
func picture(_ image: NSImage, _ side: CGFloat) -> String? {
    let from = image.size
    guard from.width > 0, from.height > 0 else { return nil }
    let k = min(1, side / max(from.width, from.height))
    let px = NSSize(width: max(1, (from.width * k).rounded()), height: max(1, (from.height * k).rounded()))
    guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(px.width), pixelsHigh: Int(px.height), bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) else { return nil }
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    image.draw(in: NSRect(origin: .zero, size: px), from: .zero, operation: .copy, fraction: 1)
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:]).map { "data:image/png;base64," + $0.base64EncodedString() }
}

private var icons: [String: String] = [:]
func appIcon(_ bundle: String) -> String {
    if let known = icons[bundle] { return known }
    guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundle) else { return "" }
    let icon = picture(NSWorkspace.shared.icon(forFile: url.path), 64) ?? ""
    icons[bundle] = icon
    return icon
}
