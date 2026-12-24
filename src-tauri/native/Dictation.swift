// Hold a key, talk, let go: the words are typed where the cursor is. Apple's recogniser does
// it on this Mac, and Island refuses to use it where it would go through Apple's servers.
import AppKit
import AVFoundation
import Speech

final class Dictation {
    static let shared = Dictation()
    private var monitors: [Any] = []
    private var key = NSEvent.ModifierFlags.function
    private var code: UInt16?
    private var engine: AVAudioEngine?
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var task: SFSpeechRecognitionTask?
    private var heard = ""
    private var starting: DispatchWorkItem?
    private var active = false

    func enable(_ on: Bool, key name: String) throws -> Bool {
        monitors.forEach(NSEvent.removeMonitor)
        monitors = []
        cancel()
        guard on else { return true }
        // The right-hand keys have their own key codes; Fn has none to tell apart.
        (key, code) = ["option": (.option, 61), "command": (.command, 54)][name] ?? (.function, nil)
        guard accessibilityAllowed() else { throw Fail("Allow Island under Privacy & Security, Accessibility, then turn this on again.") }
        guard let r = SFSpeechRecognizer(), r.supportsOnDeviceRecognition else { throw Fail("macOS has not downloaded speech for your language yet. Turn on Dictation in Keyboard settings once.") }
        AVCaptureDevice.requestAccess(for: .audio) { _ in SFSpeechRecognizer.requestAuthorization { _ in } }
        let handle: (NSEvent) -> Void = { [weak self] e in self?.changed(e) }
        monitors = [
            NSEvent.addGlobalMonitorForEvents(matching: .flagsChanged, handler: handle),
            // Any other key means the modifier is being used for a shortcut, not for talking.
            NSEvent.addGlobalMonitorForEvents(matching: .keyDown) { [weak self] _ in self?.cancel() },
        ].compactMap { $0 }
        if let m = NSEvent.addLocalMonitorForEvents(matching: .flagsChanged, handler: { handle($0); return $0 }) { monitors.append(m) }
        return true
    }

    private func changed(_ e: NSEvent) {
        if let code {
            guard e.keyCode == code else { return }
            // Its next change is always the release, even while the left key is still down.
            if active || starting != nil { return finish() }
        }
        let only = e.modifierFlags.intersection([.function, .option, .command, .control, .shift]) == key
        if only, !active, starting == nil {
            let go = DispatchWorkItem { [weak self] in self?.begin() }
            starting = go
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.25, execute: go)
        } else if !only {
            finish()
        }
    }

    private func begin() {
        starting = nil
        guard SFSpeechRecognizer.authorizationStatus() == .authorized, AVCaptureDevice.authorizationStatus(for: .audio) == .authorized else {
            return send("dictate", ["state": "error", "text": "Allow Island to use the microphone and speech recognition first."])
        }
        guard let r = SFSpeechRecognizer(), r.isAvailable else { return send("dictate", ["state": "error", "text": "Speech recognition is not ready."]) }
        let req = SFSpeechAudioBufferRecognitionRequest()
        req.requiresOnDeviceRecognition = true
        req.shouldReportPartialResults = true
        req.addsPunctuation = true
        let engine = AVAudioEngine()
        let format = engine.inputNode.outputFormat(forBus: 0)
        guard format.sampleRate > 0 else { return send("dictate", ["state": "error", "text": "No microphone was found."]) }
        engine.inputNode.installTap(onBus: 0, bufferSize: 1024, format: format) { b, _ in req.append(b) }
        do { try engine.start() } catch { return send("dictate", ["state": "error", "text": "The microphone could not be opened."]) }
        (self.engine, request, heard, active) = (engine, req, "", true)
        send("dictate", ["state": "listening", "text": ""])
        task = r.recognitionTask(with: req) { [weak self] result, _ in
            DispatchQueue.main.async {
                guard let self, self.request === req, let result else { return }
                self.heard = result.bestTranscription.formattedString
                if self.active { send("dictate", ["state": "listening", "text": self.heard]) }
                if result.isFinal { self.type() }
            }
        }
    }

    private func stopMic() {
        engine?.inputNode.removeTap(onBus: 0)
        engine?.stop()
        engine = nil
        active = false
    }

    /// The key was let go. The last words arrive a moment later.
    private func finish() {
        starting?.cancel()
        starting = nil
        guard active, let req = request else { return }
        stopMic()
        req.endAudio()
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) { [weak self] in if self?.request === req { self?.type() } }
    }

    private func type() {
        guard request != nil else { return }
        if active { stopMic() }
        let text = heard.trimmingCharacters(in: .whitespacesAndNewlines)
        task?.cancel()
        (task, request) = (nil, nil)
        if !text.isEmpty { Clipboard.shared.type(text) }
        send("dictate", ["state": text.isEmpty ? "nothing" : "typed", "text": text])
    }

    private func cancel() {
        starting?.cancel()
        starting = nil
        guard active else { return }
        stopMic()
        task?.cancel()
        (task, request) = (nil, nil)
        send("dictate", ["state": "cancelled", "text": ""])
    }
}
