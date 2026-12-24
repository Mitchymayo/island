//! A line under the closed notch with one button, such as "Mic switched to AirPods" and
//! "Use Mac mic". Nothing happens unless the button is clicked; the line leaves by itself.

use std::collections::VecDeque;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::Signals;

/// How long a line stays when the pointer is not on it.
const LIFE: Duration = Duration::from_secs(9);
/// What is left once the pointer leaves it, or the panel that covered it closes.
const AFTER: Duration = Duration::from_secs(3);
/// A line that could not be shown for this long is about something old, and is dropped.
const STALE: Duration = Duration::from_secs(60);
/// A click this soon after the line appears was meant for whatever is under it, so it goes there.
const GUARD: Duration = Duration::from_millis(600);

/// The longest a clicked line waits for its work.
const WORK: Duration = Duration::from_secs(20);

/// What a click leads to: another line with a button (usually Undo), or plain text.
pub enum Next {
    Ask(Ask),
    Say(String),
    /// The line just goes: the click already did something visible.
    Nothing,
}
type Run = Box<dyn FnOnce() -> Next + Send>;

pub struct Ask {
    text: String,
    button: &'static str,
    /// Gone once it was clicked; the line stays up until the work is done.
    run: Option<Run>,
    id: u64,
    born: Instant,
    shown: Option<(Instant, Instant)>, // since, until
}

impl Ask {
    pub fn new(text: impl Into<String>, button: &'static str, run: impl FnOnce() -> Next + Send + 'static) -> Ask {
        Ask { text: text.into(), button, run: Some(Box::new(run)), id: 0, born: Instant::now(), shown: None }
    }
}

/// Lines waiting their turn. One shows at a time.
#[derive(Default)]
pub struct Asks {
    waiting: VecDeque<Ask>,
    last_id: u64,
}

impl Asks {
    /// `first` puts it ahead of the others: the answer to a click comes before the next question.
    pub fn add(&mut self, mut ask: Ask, first: bool) {
        self.last_id += 1;
        ask.id = self.last_id;
        if first {
            self.waiting.push_front(ask);
        } else {
            self.waiting.push_back(ask);
        }
    }

    /// The line to show now: id, text and button. `busy` keeps it up: the pointer is on it, or the
    /// open panel covers it.
    pub fn now(&mut self, now: Instant, busy: bool) -> Option<(u64, String, &'static str)> {
        while let Some(ask) = self.waiting.front_mut() {
            let (_, until) = ask.shown.get_or_insert((now, now + LIFE));
            if busy {
                *until = (*until).max(now + AFTER);
            }
            if *until > now && now.saturating_duration_since(ask.born) < STALE {
                return Some((ask.id, ask.text.clone(), ask.button));
            }
            self.waiting.pop_front();
        }
        None
    }

    /// Whether the line has been there long enough to take a click.
    pub fn ready(&self, now: Instant) -> bool {
        self.waiting.front().and_then(|a| a.shown).is_some_and(|(since, _)| now.saturating_duration_since(since) >= GUARD)
    }

    /// What a click runs. Only once, and only while the line is the one showing.
    fn take(&mut self, id: u64, now: Instant) -> Option<Run> {
        let ask = self.waiting.front_mut().filter(|a| a.id == id)?;
        let run = ask.run.take()?;
        ask.shown = Some((now, now + WORK));
        ask.born = now;
        Some(run)
    }

    /// The work is done: the line goes, and its answer takes its place.
    fn finish(&mut self, id: u64, next: Option<Ask>) {
        self.waiting.retain(|a| a.id != id);
        if let Some(next) = next {
            self.add(next, true);
        }
    }
}

/// The button was clicked. The work is done off the main thread, so the notch never hangs on it.
#[tauri::command]
pub fn answer_ask(id: u64, signals: tauri::State<'_, Arc<Signals>>) {
    let signals = signals.inner().clone();
    let Some(run) = signals.asks.lock().unwrap().take(id, Instant::now()) else { return };
    thread::spawn(move || match run() {
        Next::Ask(ask) => signals.asks.lock().unwrap().finish(id, Some(ask)),
        Next::Say(text) => {
            signals.peek(text);
            signals.asks.lock().unwrap().finish(id, None);
        }
        Next::Nothing => signals.asks.lock().unwrap().finish(id, None),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> Ask {
        Ask::new(text, "Yes", || Next::Say("done".into()))
    }
    fn text(asks: &mut Asks, at: Instant, busy: bool) -> Option<String> {
        asks.now(at, busy).map(|a| a.1)
    }

    #[test]
    fn lines_take_turns_and_leave_by_themselves() {
        let (mut asks, t) = (Asks::default(), Instant::now());
        asks.add(line("one"), false);
        asks.add(line("two"), false);
        assert_eq!(text(&mut asks, t, false).as_deref(), Some("one"));
        assert_eq!(text(&mut asks, t + Duration::from_secs(8), false).as_deref(), Some("one"));
        assert_eq!(text(&mut asks, t + Duration::from_secs(10), false).as_deref(), Some("two"));
        assert_eq!(text(&mut asks, t + Duration::from_secs(30), false), None);
    }

    #[test]
    fn the_pointer_keeps_a_line_up_but_not_for_ever() {
        let (mut asks, t) = (Asks::default(), Instant::now());
        asks.add(line("one"), false);
        for s in 0..20 {
            assert!(text(&mut asks, t + Duration::from_secs(s), true).is_some());
        }
        assert!(text(&mut asks, t + Duration::from_secs(23), false).is_none());
        asks.add(line("old"), false);
        assert!(text(&mut asks, t + Duration::from_secs(90), true).is_none());
    }

    #[test]
    fn a_click_counts_once_and_not_right_away() {
        let (mut asks, t) = (Asks::default(), Instant::now());
        asks.add(line("one"), false);
        let id = asks.now(t, false).unwrap().0;
        assert!(!asks.ready(t + Duration::from_millis(200)));
        assert!(asks.ready(t + Duration::from_millis(700)));
        assert!(asks.take(id + 1, t).is_none());
        assert!(asks.take(id, t).is_some());
        assert!(asks.take(id, t).is_none());
        assert!(asks.now(t + Duration::from_secs(12), false).is_some(), "it stays while the work runs");
        asks.finish(id, Some(line("undo")));
        assert_eq!(text(&mut asks, t + Duration::from_secs(12), false).as_deref(), Some("undo"));
    }

    #[test]
    fn the_undo_line_comes_before_the_next_question() {
        let (mut asks, t) = (Asks::default(), Instant::now());
        asks.add(line("question"), false);
        asks.add(line("undo"), true);
        assert_eq!(text(&mut asks, t, false).as_deref(), Some("undo"));
    }
}
