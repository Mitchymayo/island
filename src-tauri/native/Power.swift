// Charging, low battery and the built-in screen's brightness.
import AppKit
import AVFoundation
import IOKit.ps

final class Power {
    static let shared = Power()
    private var plugged: Bool?
    private var warned = 100

    func start() {
        read(quiet: true)
        let source = IOPSNotificationCreateRunLoopSource({ _ in Power.shared.read(quiet: false) }, nil)?.takeRetainedValue()
        if let source { CFRunLoopAddSource(CFRunLoopGetMain(), source, .commonModes) }
    }

    private func read(quiet: Bool) {
        guard let blob = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(), let list = IOPSCopyPowerSourcesList(blob)?.takeRetainedValue() as? [CFTypeRef] else { return }
        for s in list {
            guard let d = IOPSGetPowerSourceDescription(blob, s)?.takeUnretainedValue() as? Json, d[kIOPSTypeKey] as? String == kIOPSInternalBatteryType,
                  let level = d[kIOPSCurrentCapacityKey] as? Int else { continue }
            let now = d[kIOPSPowerSourceStateKey] as? String == kIOPSACPowerValue
            if !quiet, let plugged, plugged != now { send("power", ["plugged": now, "level": level]) }
            plugged = now
            if now { warned = 100 }
            for mark in [20, 10, 5] where !now && level <= mark && warned > mark {
                warned = mark
                if !quiet { send("battery.low", ["level": level]) }
            }
        }
    }
}

/// macOS has no public call for the built-in screen's brightness; Control Center uses this one.
enum Bright {
    private static let lib = dlopen("/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices", RTLD_NOW)
    private static var screen: CGDirectDisplayID? {
        var ids = [CGDirectDisplayID](repeating: 0, count: 16), n: UInt32 = 0
        CGGetOnlineDisplayList(16, &ids, &n)
        return ids.prefix(Int(n)).first { CGDisplayIsBuiltin($0) != 0 }
    }
    static func get() -> Float? {
        guard let screen, let f = dlsym(lib, "DisplayServicesGetBrightness") else { return nil }
        var v: Float = 0
        let get = unsafeBitCast(f, to: (@convention(c) (CGDirectDisplayID, UnsafeMutablePointer<Float>) -> Int32).self)
        return get(screen, &v) == 0 ? v : nil
    }
    static func set(_ v: Float) {
        guard let screen, let f = dlsym(lib, "DisplayServicesSetBrightness") else { return }
        _ = unsafeBitCast(f, to: (@convention(c) (CGDirectDisplayID, Float) -> Int32).self)(screen, min(1, max(0.02, v)))
    }
}

enum AVCaptureEffects {
    static func show() { AVCaptureDevice.showSystemUserInterface(.videoEffects) }
}
