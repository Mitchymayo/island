// Sound: the Mac's own volume, a volume for each app, which app has the microphone, and
// Bluetooth headphones coming and going.
//
// A volume for one app works by catching that app's sound (a "process tap", which macOS allows
// after asking for System Audio Recording) and playing it again louder or softer. An app left at
// 100% is never touched, and nothing is recorded or stored.
import AppKit
import AudioToolbox
import CoreAudio

private func address(_ s: AudioObjectPropertySelector, _ scope: AudioObjectPropertyScope = kAudioObjectPropertyScopeGlobal) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress(mSelector: s, mScope: scope, mElement: kAudioObjectPropertyElementMain)
}
private let system = AudioObjectID(kAudioObjectSystemObject)

private func value<T>(_ id: AudioObjectID, _ s: AudioObjectPropertySelector, _ start: T, _ scope: AudioObjectPropertyScope = kAudioObjectPropertyScopeGlobal) -> T? {
    var a = address(s, scope), v = start, size = UInt32(MemoryLayout<T>.size)
    return AudioObjectGetPropertyData(id, &a, 0, nil, &size, &v) == noErr ? v : nil
}
private func text(_ id: AudioObjectID, _ s: AudioObjectPropertySelector) -> String? {
    var a = address(s), size = UInt32(MemoryLayout<CFString?>.size)
    var v: Unmanaged<CFString>?
    return AudioObjectGetPropertyData(id, &a, 0, nil, &size, &v) == noErr ? v?.takeRetainedValue() as String? : nil
}
private func ids(_ s: AudioObjectPropertySelector) -> [AudioObjectID] {
    var a = address(s), size: UInt32 = 0
    guard AudioObjectGetPropertyDataSize(system, &a, 0, nil, &size) == noErr else { return [] }
    var list = [AudioObjectID](repeating: 0, count: Int(size) / MemoryLayout<AudioObjectID>.size)
    return AudioObjectGetPropertyData(system, &a, 0, nil, &size, &list) == noErr ? list : []
}

/// One app whose sound passes through Island on its way to the speakers.
private final class Route {
    let objects: [AudioObjectID]
    let device: AudioObjectID
    let gain = UnsafeMutablePointer<Float>.allocate(capacity: 1)
    private var tap = AudioObjectID(0), box = AudioObjectID(0)
    private var proc: AudioDeviceIOProcID?

    init(_ objects: [AudioObjectID], _ device: AudioObjectID, _ level: Float) throws {
        self.objects = objects
        self.device = device
        gain.initialize(to: level)
        let d = CATapDescription(stereoMixdownOfProcesses: objects)
        d.isPrivate = true
        d.muteBehavior = .mutedWhenTapped
        guard AudioHardwareCreateProcessTap(d, &tap) == noErr, tap != 0 else {
            throw Fail("macOS did not allow it. Allow Island under Privacy & Security, Screen & System Audio Recording.")
        }
        guard let out = text(device, kAudioDevicePropertyDeviceUID) else { stop(); throw Fail("The speakers could not be found.") }
        let plan: Json = [
            kAudioAggregateDeviceNameKey: "Island", kAudioAggregateDeviceUIDKey: UUID().uuidString,
            kAudioAggregateDeviceMainSubDeviceKey: out, kAudioAggregateDeviceIsPrivateKey: true, kAudioAggregateDeviceTapAutoStartKey: true,
            kAudioAggregateDeviceSubDeviceListKey: [[kAudioSubDeviceUIDKey: out]],
            kAudioAggregateDeviceTapListKey: [[kAudioSubTapUIDKey: d.uuid.uuidString, kAudioSubTapDriftCompensationKey: true]],
        ]
        guard AudioHardwareCreateAggregateDevice(plan as CFDictionary, &box) == noErr else { stop(); throw Fail("That app's sound could not be caught.") }
        let gain = self.gain
        let made = AudioDeviceCreateIOProcIDWithBlock(&proc, box, nil) { _, input, _, output, _ in
            let from = UnsafeMutableAudioBufferListPointer(UnsafeMutablePointer(mutating: input)), to = UnsafeMutableAudioBufferListPointer(output)
            for b in to { if let p = b.mData { memset(p, 0, Int(b.mDataByteSize)) } }
            // The tap's stereo sound is the last input; a device with its own mic puts that first.
            guard let src = from.last, let s = src.mData?.assumingMemoryBound(to: Float.self), src.mNumberChannels > 0,
                  let dst = to.first, let o = dst.mData?.assumingMemoryBound(to: Float.self), dst.mNumberChannels > 0 else { return }
            let sc = Int(src.mNumberChannels), dc = Int(dst.mNumberChannels), g = gain.pointee
            let frames = min(Int(src.mDataByteSize) / 4 / sc, Int(dst.mDataByteSize) / 4 / dc)
            for f in 0..<frames {
                for c in 0..<min(2, dc) { o[f * dc + c] = max(-1, min(1, s[f * sc + min(c, sc - 1)] * g)) }
            }
        }
        guard made == noErr, AudioDeviceStart(box, proc) == noErr else { stop(); throw Fail("That app's sound could not be caught.") }
    }

    func stop() {
        if box != 0 {
            if let proc { AudioDeviceStop(box, proc); AudioDeviceDestroyIOProcID(box, proc) }
            AudioHardwareDestroyAggregateDevice(box)
        }
        if tap != 0 { AudioHardwareDestroyProcessTap(tap) }
        (proc, box, tap) = (nil, 0, 0)
    }
    deinit { stop(); gain.deallocate() }
}

/// Whether macOS said no to catching sound. A refused catch still silences the app, so it must
/// not be tried. macOS has no public way to ask this.
private let soundRefused: () -> Bool = {
    typealias Ask = @convention(c) (CFString, CFDictionary?) -> Int
    guard let lib = dlopen("/System/Library/PrivateFrameworks/TCC.framework/TCC", RTLD_NOW), let f = dlsym(lib, "TCCAccessPreflight") else { return { false } }
    let ask = unsafeBitCast(f, to: Ask.self)
    return { ask("kTCCServiceAudioCapture" as CFString, nil) == 1 }
}()

final class Sound {
    static let shared = Sound()
    private var routes: [String: Route] = [:]
    private var levels = UserDefaults.standard.dictionary(forKey: "appVolumes") as? [String: Double] ?? [:]
    private var call: (bundle: String, since: Date)?
    private var headphones = Set<AudioObjectID>()
    /// How many looks in a row a caught app has been silent, and the sound connections watched for its return.
    private var quiet: [String: Int] = [:]
    private var watched = Set<AudioObjectID>()

    func start() {
        headphones = bluetooth()
        let t = Timer(timeInterval: 2, repeats: true) { [weak self] _ in self?.tick() }
        t.tolerance = 0.5
        RunLoop.main.add(t, forMode: .common)
    }

    private func bluetooth() -> Set<AudioObjectID> {
        Set(ids(kAudioHardwarePropertyDevices).filter {
            let kind = value($0, kAudioDevicePropertyTransportType, UInt32(0))
            return kind == kAudioDeviceTransportTypeBluetooth || kind == kAudioDeviceTransportTypeBluetoothLE
        })
    }

    private struct App { var bundle: String; var name: String; var objects: [AudioObjectID]; var playing: Bool; var recording: Bool }

    /// Apps that have opened a sound connection. Helpers are counted with the app they belong to.
    private func running() -> [App] {
        var found: [String: App] = [:]
        let apps = NSWorkspace.shared.runningApplications.filter { $0.activationPolicy != .prohibited && $0.bundleIdentifier != nil }
        for o in ids(kAudioHardwarePropertyProcessObjectList) {
            let raw = text(o, kAudioProcessPropertyBundleID) ?? ""
            let pid = value(o, kAudioProcessPropertyPID, pid_t(0)) ?? 0
            guard pid != getpid() else { continue }
            let owner = apps.first { $0.processIdentifier == pid } ?? apps.filter { !raw.isEmpty && raw.hasPrefix($0.bundleIdentifier!) }.max { $0.bundleIdentifier!.count < $1.bundleIdentifier!.count }
                ?? (raw.hasPrefix("com.apple.WebKit") ? apps.first { $0.bundleIdentifier == "com.apple.Safari" } : nil)
            guard let owner, let bundle = owner.bundleIdentifier else { continue }
            var a = found[bundle] ?? App(bundle: bundle, name: owner.localizedName ?? bundle, objects: [], playing: false, recording: false)
            a.objects.append(o)
            a.playing = a.playing || (value(o, kAudioProcessPropertyIsRunningOutput, UInt32(0)) ?? 0) != 0
            a.recording = a.recording || (value(o, kAudioProcessPropertyIsRunningInput, UInt32(0)) ?? 0) != 0
            found[bundle] = a
        }
        return found.values.sorted { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }
    }

    func apps() -> [Json] {
        running().filter { $0.playing || routes[$0.bundle] != nil || levels[$0.bundle] != nil }.map {
            ["bundle": $0.bundle, "name": $0.name, "level": levels[$0.bundle] ?? 1, "playing": $0.playing, "icon": appIcon($0.bundle)]
        }
    }

    func set(bundle: String, level: Float) throws {
        let level = min(2, max(0, level))
        if abs(level - 1) < 0.01 {
            levels[bundle] = nil
            routes[bundle] = nil
        } else {
            if let r = routes[bundle] { r.gain.pointee = level } else if let app = running().first(where: { $0.bundle == bundle }) {
                if soundRefused() { throw Fail("Allow Island under Privacy & Security, Screen & System Audio Recording.") }
                routes[bundle] = try Route(app.objects, output, level)
            } else { throw Fail("That app is not playing anything.") }
            levels[bundle] = Double(level)
        }
        UserDefaults.standard.set(levels, forKey: "appVolumes")
    }

    private var output: AudioObjectID { value(system, kAudioHardwarePropertyDefaultOutputDevice, AudioObjectID(0)) ?? 0 }
    private var input: AudioObjectID { value(system, kAudioHardwarePropertyDefaultInputDevice, AudioObjectID(0)) ?? 0 }

    func mac() -> Json {
        let level = value(output, kAudioHardwareServiceDeviceProperty_VirtualMainVolume, Float(0), kAudioObjectPropertyScopeOutput)
        let muted = value(output, kAudioDevicePropertyMute, UInt32(0), kAudioObjectPropertyScopeOutput) ?? 0
        return ["level": level.map { $0 as Any } ?? NSNull(), "muted": muted != 0, "device": text(output, kAudioObjectPropertyName) ?? ""]
    }
    func setMac(_ v: Float) {
        var a = address(kAudioHardwareServiceDeviceProperty_VirtualMainVolume, kAudioObjectPropertyScopeOutput), v = min(1, max(0, v))
        AudioObjectSetPropertyData(output, &a, 0, nil, 4, &v)
        var m = address(kAudioDevicePropertyMute, kAudioObjectPropertyScopeOutput), off = UInt32(v == 0 ? 1 : 0)
        AudioObjectSetPropertyData(output, &m, 0, nil, 4, &off)
    }

    // The microphone.
    func micState() -> Json {
        let muted = value(input, kAudioDevicePropertyMute, UInt32(0), kAudioObjectPropertyScopeInput) ?? 0
        var r: Json = ["muted": muted != 0, "device": text(input, kAudioObjectPropertyName) ?? ""]
        if let call { r["bundle"] = call.bundle; r["secs"] = Int(-call.since.timeIntervalSinceNow) }
        return r
    }
    func muteMic(_ on: Bool) -> Bool {
        var a = address(kAudioDevicePropertyMute, kAudioObjectPropertyScopeInput), v = UInt32(on ? 1 : 0)
        var can = DarwinBoolean(false)
        guard AudioObjectIsPropertySettable(input, &a, &can) == noErr, can.boolValue else { return false }
        return AudioObjectSetPropertyData(input, &a, 0, nil, 4, &v) == noErr
    }

    /// Apps that hold a call. Anything else that opens the mic (dictation, a recorder) is not a call.
    private static let calls = ["com.apple.FaceTime", "us.zoom.xos", "com.microsoft.teams", "com.tinyspeck.slackmacgap", "com.hnc.Discord", "ru.keepcoder.Telegram", "org.telegram", "net.whatsapp.WhatsApp", "com.webex", "com.cisco.webex",
                                "com.google.Chrome", "com.apple.Safari", "com.brave.Browser", "org.mozilla.firefox", "company.thebrowser"]

    private func watch(_ o: AudioObjectID) {
        guard watched.insert(o).inserted else { return }
        var a = address(kAudioProcessPropertyIsRunningOutput)
        AudioObjectAddPropertyListenerBlock(o, &a, .main) { [weak self] _, _ in self?.tick() }
    }

    private func tick() {
        // Looking at every app costs a little, so only when something is making or taking sound.
        let busy = call != nil || !levels.isEmpty || ids(kAudioHardwarePropertyDevices).contains { (value($0, kAudioDevicePropertyDeviceIsRunningSomewhere, UInt32(0)) ?? 0) != 0 }
        let apps = busy ? running() : []
        let now = apps.first { a in a.recording && Self.calls.contains { a.bundle.hasPrefix($0) } }
        if now?.bundle != call?.bundle {
            if let now { call = (now.bundle, Date()) } else { call = nil }
            send("call", now.map { ["bundle": $0.bundle, "name": $0.name, "icon": appIcon($0.bundle)] } ?? [:])
        }
        // Headphones that just arrived.
        let devices = bluetooth()
        let names = Set(devices.subtracting(headphones).compactMap { text($0, kAudioObjectPropertyName) })
        headphones = devices
        names.forEach { send("headphones", ["name": $0]) }
        // A level set earlier comes back when its app plays again. New helpers or speakers need a new route.
        if !levels.isEmpty, soundRefused() { return routes.removeAll() }
        for (bundle, level) in levels {
            guard let app = apps.first(where: { $0.bundle == bundle }) else { routes[bundle] = nil; continue }
            // Catching a silent app keeps the Mac awake, so it stops after half a minute. The app's
            // own next sound starts it again at once.
            quiet[bundle] = app.playing ? 0 : (quiet[bundle] ?? 0) + 1
            if !app.playing, quiet[bundle]! >= 15 {
                routes[bundle] = nil
                app.objects.forEach(watch)
                continue
            }
            if let r = routes[bundle], r.device == output, Set(r.objects) == Set(app.objects) { continue }
            guard app.playing || routes[bundle] != nil else { continue }
            routes[bundle] = nil
            routes[bundle] = try? Route(app.objects, output, Float(level))
        }
    }
}
