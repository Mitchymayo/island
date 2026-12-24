// A panel under a menu bar icon: what is playing, a few switches and live numbers. Rust sends
// the numbers while it is open, and does whatever its buttons ask.
import AppKit
import SwiftUI

final class MenuModel: ObservableObject {
    @Published var data: Json = [:]
    func num(_ k: String) -> Double { (data[k] as? NSNumber)?.doubleValue ?? 0 }
    func str(_ k: String) -> String { data[k] as? String ?? "" }
    func flag(_ k: String) -> Bool { data[k] as? Bool ?? false }
}

final class MenuPanel: NSObject, NSPopoverDelegate {
    static let shared = MenuPanel()
    private var item: NSStatusItem?
    private let model = MenuModel()
    private lazy var popover: NSPopover = {
        let p = NSPopover()
        p.behavior = .transient
        p.delegate = self
        let host = NSHostingController(rootView: MenuView(model: model))
        host.sizingOptions = []
        p.contentViewController = host
        return p
    }()

    func enable(_ on: Bool) {
        if on, item == nil {
            let i = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
            i.button?.image = NSImage(systemSymbolName: "capsule.fill", accessibilityDescription: "Island")
            i.button?.target = self
            i.button?.action = #selector(click)
            item = i
        } else if !on, let i = item {
            popover.close()
            NSStatusBar.system.removeStatusItem(i)
            item = nil
        }
    }
    @objc private func click() {
        guard let b = item?.button else { return }
        if popover.isShown { return popover.close() }
        send("menu", ["open": true])
        // Sized before it shows: a panel that changes size afterwards hangs too low.
        if let host = popover.contentViewController as? NSHostingController<MenuView> { popover.contentSize = host.sizeThatFits(in: NSSize(width: 2000, height: 2000)) }
        popover.show(relativeTo: b.bounds, of: b, preferredEdge: .minY)
        popover.contentViewController?.view.window?.makeKey()
    }
    func popoverDidClose(_ n: Notification) { send("menu", ["open": false]) }
    func update(_ d: Json) { model.data = d }
}

private func act(_ name: String, _ value: Any = NSNull()) { send("menu.do", ["what": name, "value": value]) }

private struct MenuView: View {
    @ObservedObject var model: MenuModel

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(model.str("title").isEmpty ? "Nothing is playing" : model.str("title")).font(.headline).lineLimit(1)
                    Text(model.str("artist")).font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 0)
                button("backward.fill", "Previous track") { act("previous") }
                button(model.flag("playing") ? "pause.fill" : "play.fill", model.flag("playing") ? "Pause" : "Play") { act("playpause") }
                button("forward.fill", "Next track") { act("next") }
            }
            Divider()
            HStack(spacing: 8) {
                toggle("Keep awake", "cup.and.saucer.fill", model.flag("awake")) { act("awake", !model.flag("awake")) }
                toggle(model.str("timer").isEmpty ? "25 min timer" : model.str("timer"), "timer", !model.str("timer").isEmpty) { act("timer") }
                toggle("Mute mic", "mic.slash.fill", model.flag("mic_muted")) { act("mic", !model.flag("mic_muted")) }
                toggle("Apps", "square.grid.3x3.fill", false) { act("grid") }
            }
            Divider()
            HStack(spacing: 8) {
                stat("CPU", "\(Int(model.num("cpu")))%")
                stat("Memory", "\(Int(model.num("mem")))%")
                stat("Free", "\(Int(model.num("disk"))) GB")
                stat("Down", model.str("down"))
                stat("Up", model.str("up"))
            }
            if !model.str("next").isEmpty { Label(model.str("next"), systemImage: "calendar").font(.callout).lineLimit(1) }
        }
        .padding(14)
        .frame(width: 340)
    }
    private func button(_ icon: String, _ label: String, _ go: @escaping () -> Void) -> some View {
        Button(action: go) { Image(systemName: icon).frame(width: 26, height: 26) }.buttonStyle(.borderless).accessibilityLabel(label)
    }
    private func toggle(_ name: String, _ icon: String, _ on: Bool, _ go: @escaping () -> Void) -> some View {
        Button(action: go) {
            VStack(spacing: 5) { Image(systemName: icon).font(.title3).frame(height: 20); Text(name).font(.caption2).lineLimit(1).monospacedDigit() }
                .frame(maxWidth: .infinity, minHeight: 50)
                .foregroundStyle(on ? AnyShapeStyle(.background) : AnyShapeStyle(.primary))
                .background(RoundedRectangle(cornerRadius: 12).fill(on ? AnyShapeStyle(.primary) : AnyShapeStyle(.quaternary)))
        }.buttonStyle(.plain).accessibilityAddTraits(on ? .isSelected : [])
    }
    private func stat(_ name: String, _ v: String) -> some View {
        VStack(spacing: 1) { Text(v).font(.callout.weight(.semibold)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.7); Text(name).font(.caption2).foregroundStyle(.secondary) }.frame(maxWidth: .infinity)
    }
}
