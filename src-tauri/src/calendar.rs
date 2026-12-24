//! The next calendar event, read with Apple's EventKit. Nothing is written to the
//! calendar and nothing leaves this Mac.

use std::sync::Mutex;

use objc2::msg_send;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2_foundation::NSString;

#[link(name = "EventKit", kind = "framework")]
unsafe extern "C" {}

/// The join link of the event last shown, so the Join button can only open that.
pub struct JoinLink(pub Mutex<Option<String>>);

#[derive(serde::Serialize, Clone, Default)]
pub struct Next {
    /// "ok", "ask" (never asked yet) or "denied".
    access: &'static str,
    pub title: Option<String>,
    /// Start time, seconds since 1970.
    pub start: Option<f64>,
    pub has_link: bool,
}

fn status() -> isize {
    let Some(cls) = AnyClass::get(c"EKEventStore") else { return 2 };
    unsafe { msg_send![cls, authorizationStatusForEntityType: 0isize] }
}

pub fn allowed() -> bool {
    status() == 3
}

unsafe fn text(obj: *mut AnyObject, getter: objc2::runtime::Sel) -> String {
    unsafe {
        let s: Option<Retained<NSString>> = msg_send![obj, performSelector: getter];
        s.map(|s| s.to_string()).unwrap_or_default()
    }
}

/// Finds a video-meeting link in an event's address, place or notes.
fn meeting_link(fields: &[String]) -> Option<String> {
    const HOSTS: [&str; 5] = ["zoom.us", "meet.google.com", "teams.microsoft.com", "webex.com", "facetime.apple.com"];
    fields.iter().find_map(|f| {
        f.match_indices("https://").find_map(|(i, _)| {
            let link: String = f[i..].chars().take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '<' | '>' | ')' | ']')).collect();
            // The site itself, not just the name somewhere in the address.
            let site = link["https://".len()..].split(['/', '?', '#', '\\']).next().unwrap_or("").to_lowercase();
            HOSTS.iter().any(|h| site == *h || site.strip_suffix(h).is_some_and(|s| s.ends_with('.') && !s.contains('@'))).then_some(link)
        })
    })
}

/// The next event that has not ended, within two days. All-day events are left out.
pub fn next(link: &JoinLink) -> Next {
    let access = match status() {
        3 => "ok",
        0 => "ask",
        _ => "denied",
    };
    if access != "ok" {
        return Next { access, ..Default::default() };
    }
    autoreleasepool(|_| unsafe {
        let none = Next { access, ..Default::default() };
        let (Some(store_cls), Some(date_cls)) = (AnyClass::get(c"EKEventStore"), AnyClass::get(c"NSDate")) else { return none };
        let store: *mut AnyObject = msg_send![store_cls, new];
        let now: *mut AnyObject = msg_send![date_cls, date];
        let now_secs: f64 = msg_send![now, timeIntervalSince1970];
        let end: *mut AnyObject = msg_send![date_cls, dateWithTimeIntervalSinceNow: 172_800.0f64];
        let nil: *mut AnyObject = std::ptr::null_mut();
        let pred: *mut AnyObject = msg_send![store, predicateForEventsWithStartDate: now, endDate: end, calendars: nil];
        let events: *mut AnyObject = msg_send![store, eventsMatchingPredicate: pred];
        let n: usize = if events.is_null() { 0 } else { msg_send![events, count] };
        let mut best: Option<(f64, *mut AnyObject)> = None;
        for i in 0..n {
            let ev: *mut AnyObject = msg_send![events, objectAtIndex: i];
            let all_day: Bool = msg_send![ev, isAllDay];
            if all_day.as_bool() {
                continue;
            }
            let start: *mut AnyObject = msg_send![ev, startDate];
            let finish: *mut AnyObject = msg_send![ev, endDate];
            let (start, finish): (f64, f64) = (msg_send![start, timeIntervalSince1970], msg_send![finish, timeIntervalSince1970]);
            if finish > now_secs && best.is_none_or(|(b, _)| start < b) {
                best = Some((start, ev));
            }
        }
        let result = match best {
            None => {
                *link.0.lock().unwrap() = None;
                none
            }
            Some((start, ev)) => {
                let url: *mut AnyObject = msg_send![ev, URL];
                let address = if url.is_null() { String::new() } else { text(url, objc2::sel!(absoluteString)) };
                let found = meeting_link(&[address, text(ev, objc2::sel!(location)), text(ev, objc2::sel!(notes))]);
                let has_link = found.is_some();
                *link.0.lock().unwrap() = found;
                Next { access, title: Some(text(ev, objc2::sel!(title))), start: Some(start), has_link }
            }
        };
        let _: () = msg_send![store, release];
        result
    })
}

#[derive(serde::Serialize)]
pub struct DayEvent {
    title: String,
    start: f64,
    end: f64,
    all_day: bool,
    place: String,
    link: Option<String>,
}

/// Today and tomorrow, in order. Events that have ended are left out.
#[tauri::command(async)]
pub fn day_events() -> Vec<DayEvent> {
    if !allowed() {
        return Vec::new();
    }
    autoreleasepool(|_| unsafe {
        let (Some(store_cls), Some(date_cls), Some(cal_cls)) = (AnyClass::get(c"EKEventStore"), AnyClass::get(c"NSDate"), AnyClass::get(c"NSCalendar")) else { return Vec::new() };
        let store: *mut AnyObject = msg_send![store_cls, new];
        let now: *mut AnyObject = msg_send![date_cls, date];
        let cal: *mut AnyObject = msg_send![cal_cls, currentCalendar];
        let in_two: *mut AnyObject = msg_send![date_cls, dateWithTimeIntervalSinceNow: 172_800.0f64];
        let end: *mut AnyObject = msg_send![cal, startOfDayForDate: in_two];
        let nil: *mut AnyObject = std::ptr::null_mut();
        let pred: *mut AnyObject = msg_send![store, predicateForEventsWithStartDate: now, endDate: end, calendars: nil];
        let events: *mut AnyObject = msg_send![store, eventsMatchingPredicate: pred];
        let n: usize = if events.is_null() { 0 } else { msg_send![events, count] };
        let mut out = Vec::new();
        for i in 0..n {
            let ev: *mut AnyObject = msg_send![events, objectAtIndex: i];
            let all_day: Bool = msg_send![ev, isAllDay];
            let (s, e): (*mut AnyObject, *mut AnyObject) = (msg_send![ev, startDate], msg_send![ev, endDate]);
            let url: *mut AnyObject = msg_send![ev, URL];
            let address = if url.is_null() { String::new() } else { text(url, objc2::sel!(absoluteString)) };
            let place = text(ev, objc2::sel!(location));
            let link = meeting_link(&[address, place.clone(), text(ev, objc2::sel!(notes))]);
            out.push(DayEvent { title: text(ev, objc2::sel!(title)), start: msg_send![s, timeIntervalSince1970], end: msg_send![e, timeIntervalSince1970], all_day: all_day.as_bool(), place, link });
        }
        let _: () = msg_send![store, release];
        out.sort_by(|a, b| a.start.total_cmp(&b.start));
        out
    })
}

/// Opens a meeting from the day's list. The link must be one that is in the calendar now.
#[tauri::command(async)]
pub fn join_link(link: String) -> Result<(), String> {
    if !day_events().iter().any(|e| e.link.as_ref() == Some(&link)) {
        return Err("That event is no longer in the calendar.".into());
    }
    std::process::Command::new("/usr/bin/open").arg(&link).status().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command(async)]
pub fn next_event(link: tauri::State<'_, JoinLink>) -> Next {
    next(&link)
}

/// Shows the macOS question that lets Island read the calendar. Only runs when the
/// button in the panel is pressed.
#[tauri::command]
pub fn calendar_ask() {
    let Some(cls) = AnyClass::get(c"EKEventStore") else { return };
    unsafe {
        // The store must outlive the question, so it is deliberately kept for good.
        let store: *mut AnyObject = msg_send![cls, new];
        let done = block2::RcBlock::new(|_granted: Bool, _error: *mut AnyObject| {});
        let _: () = msg_send![store, requestFullAccessToEventsWithCompletion: &*done];
    }
}

/// Opens the meeting link of the event that is showing.
#[tauri::command(async)]
pub fn join_event(link: tauri::State<'_, JoinLink>) -> Result<(), String> {
    let url = link.0.lock().unwrap().clone().ok_or("That event has no meeting link.")?;
    std::process::Command::new("/usr/bin/open").arg(&url).status().map_err(|e| e.to_string())?;
    Ok(())
}
