import Carbon.HIToolbox

/// The window shortcuts, through Carbon's RegisterEventHotKey. It needs no permission and
/// swallows the keystroke, which is what every snapping app still uses.
enum HotKeys {
    private static var handlers: [UInt32: () -> Void] = [:]
    private static var refs: [EventHotKeyRef] = []
    private static var nextID: UInt32 = 1
    private static var installed = false
    private static let signature: OSType = 0x4449_5354 // 'DIST'

    /// Registers one hotkey. Returns false if macOS refused it (usually already taken).
    static func register(keyCode: UInt32, modifiers: UInt32, handler: @escaping () -> Void) -> Bool {
        guard installHandlerIfNeeded() else { return false }
        let id = nextID
        nextID += 1
        var ref: EventHotKeyRef?
        let status = RegisterEventHotKey(keyCode, modifiers, EventHotKeyID(signature: signature, id: id),
                                         GetApplicationEventTarget(), 0, &ref)
        guard status == noErr, let ref else { return false }
        handlers[id] = handler
        refs.append(ref)
        return true
    }

    static func removeAll() {
        refs.forEach { UnregisterEventHotKey($0) }
        refs.removeAll()
        handlers.removeAll()
    }

    private static func installHandlerIfNeeded() -> Bool {
        guard !installed else { return true }
        var spec = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        let status = InstallEventHandler(GetApplicationEventTarget(), { _, event, _ in
            var id = EventHotKeyID()
            let status = GetEventParameter(event, EventParamName(kEventParamDirectObject),
                                           EventParamType(typeEventHotKeyID), nil,
                                           MemoryLayout<EventHotKeyID>.size, nil, &id)
            // Island's other shortcuts arrive here too. They belong to the Rust side, so pass them on.
            guard status == noErr, id.signature == HotKeys.signature, let run = HotKeys.handlers[id.id] else { return OSStatus(eventNotHandledErr) }
            run()
            return noErr
        }, 1, &spec, nil, nil)
        installed = status == noErr
        return installed
    }
}
