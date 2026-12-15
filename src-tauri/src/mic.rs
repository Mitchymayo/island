//! Offers the Mac's own microphone when macOS moves the mic to Bluetooth headphones. Their mic
//! makes the sound in them worse while it is in use. Island only offers; it never switches alone.

use std::ffi::c_void;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::ask::{Ask, Next};
use crate::extras::{code, device_ids, device_name, has_streams, AudioObjectGetPropertyData, AudioObjectSetPropertyData, Address, GLOBAL, SYSTEM};
use crate::Signals;

const DEFAULT_INPUT: u32 = code(b"dIn ");
const INPUT: u32 = code(b"inpt");
const TRANSPORT: u32 = code(b"tran");

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    BuiltIn,
    Bluetooth,
    Other,
}

fn number(id: u32, selector: u32) -> u32 {
    let addr = Address { selector, scope: GLOBAL, element: 0 };
    let (mut value, mut size) = (0u32, 4u32);
    unsafe { AudioObjectGetPropertyData(id, &addr, 0, std::ptr::null(), &mut size, (&mut value as *mut u32).cast()) };
    value
}

fn current() -> u32 {
    number(SYSTEM, DEFAULT_INPUT)
}

fn kind(id: u32) -> Kind {
    match &number(id, TRANSPORT).to_be_bytes() {
        b"bltn" => Kind::BuiltIn,
        b"blue" | b"blea" => Kind::Bluetooth,
        _ => Kind::Other,
    }
}

fn built_in() -> Option<u32> {
    device_ids().into_iter().find(|id| kind(*id) == Kind::BuiltIn && has_streams(*id, INPUT))
}

fn set(id: u32) -> bool {
    let addr = Address { selector: DEFAULT_INPUT, scope: GLOBAL, element: 0 };
    let sent = unsafe { AudioObjectSetPropertyData(SYSTEM, &addr, 0, std::ptr::null(), 4, (&id as *const u32).cast::<c_void>()) } == 0;
    // Core Audio may take a moment, or quietly refuse a device that has just gone.
    sent && (0..20).any(|_| {
        let done = current() == id;
        if !done {
            thread::sleep(Duration::from_millis(50));
        }
        done
    })
}

/// With the lid shut the Mac's own mic is switched off, so there is nothing to offer.
fn lid_shut() -> bool {
    Command::new("/usr/sbin/ioreg")
        .args(["-r", "-k", "AppleClamshellState", "-d", "1"])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("\"AppleClamshellState\" = Yes"))
}

/// Remembers which mic was in use and says when a change is worth a line.
struct Watch {
    settled: u32,
    /// Seen once; headphones flip back and forth for a moment while they connect.
    pending: u32,
}

impl Watch {
    /// The newly chosen mic, once it has been the same for two looks in a row.
    fn look(&mut self, now: u32) -> Option<u32> {
        if now == self.settled || now == 0 {
            self.pending = self.settled;
            return None;
        }
        if now != self.pending {
            self.pending = now;
            return None;
        }
        self.settled = now;
        Some(now)
    }
}

/// `ours` is the last mic Island itself chose: putting the headphones back is not news.
fn worth_asking(now: u32, kind: Kind, ours: u32, built_in: Option<u32>) -> bool {
    kind == Kind::Bluetooth && now != ours && built_in.is_some()
}

fn switch_to(id: u32, ours: &AtomicU32) -> bool {
    ours.store(id, Ordering::Relaxed);
    let done = set(id);
    if !done {
        ours.store(0, Ordering::Relaxed);
    }
    done
}

fn ask(headphones: u32, name: String, ours: Arc<AtomicU32>) -> Ask {
    Ask::new(format!("Mic switched to {name}"), "Use Mac mic", move || {
        if current() != headphones {
            return Next::Say("The mic has changed since".into());
        }
        // Looked up again: it may have gone since the line appeared.
        if !built_in().is_some_and(|id| switch_to(id, &ours)) {
            return Next::Say("macOS did not switch the mic".into());
        }
        Next::Ask(Ask::new("Using the Mac's mic", "Undo", move || {
            Next::Say(if switch_to(headphones, &ours) { format!("Mic is {name} again") } else { format!("{name} is no longer connected") })
        }))
    })
}

pub fn start(signals: Arc<Signals>, on: impl Fn() -> bool + Send + 'static) {
    thread::spawn(move || {
        let first = current();
        let mut watch = Watch { settled: first, pending: first };
        let ours = Arc::new(AtomicU32::new(0));
        loop {
            thread::sleep(Duration::from_secs(1));
            let Some(now) = watch.look(current()) else { continue };
            let last = ours.load(Ordering::Relaxed);
            // Any other change clears it, so the next time the headphones take over is news again.
            if now != last {
                ours.store(0, Ordering::Relaxed);
            }
            if on() && worth_asking(now, kind(now), last, built_in()) && !lid_shut() {
                signals.ask(ask(now, device_name(now).unwrap_or_else(|| "headphones".into()), ours.clone()));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_counts_once_it_has_settled() {
        let mut w = Watch { settled: 1, pending: 1 };
        assert_eq!([1, 2, 1, 2, 2, 2, 0, 2, 1, 1].map(|n| w.look(n)), [None, None, None, None, Some(2), None, None, None, None, Some(1)]);
    }

    #[test]
    fn only_bluetooth_mics_chosen_by_macos_are_asked_about() {
        assert!(worth_asking(7, Kind::Bluetooth, 0, Some(1)));
        assert!(worth_asking(7, Kind::Bluetooth, 1, Some(1)));
        assert!(!worth_asking(7, Kind::Bluetooth, 7, Some(1)), "Undo put it back");
        assert!(!worth_asking(7, Kind::Other, 0, Some(1)), "a USB mic was plugged in on purpose");
        assert!(!worth_asking(1, Kind::BuiltIn, 0, Some(1)));
        assert!(!worth_asking(7, Kind::Bluetooth, 0, None), "a Mac without its own mic");
    }

    /// Reads this Mac's real devices and changes nothing: `cargo test real_mics -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_mics() {
        for id in device_ids().into_iter().filter(|id| has_streams(*id, INPUT)) {
            println!("{id} {:?} {:?}", device_name(id), kind(id));
        }
        println!("current {} built-in {:?} lid shut {}", current(), built_in(), lid_shut());
        assert!(current() == 0 || set(current()), "choosing the mic already in use works");
    }
}
