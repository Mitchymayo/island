//! Who is on the Dock: one worker for each Claude session, each with his own desk and colour.

use crate::sessions::Session;
use crate::walker::{Mood, Pose, Scene, Walker};

pub const MOST: usize = 8;
/// From one desk to the next, and from one row to the row behind it.
pub const PITCH: f64 = 80.0;
pub const ROW: f64 = 32.0;

/// The strip of screen they live in. Everything is measured from its bottom left.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Strip {
    pub left: f64,
    /// Where strolling ends and the way to the desks begins.
    pub right: f64,
    pub top: f64,
    pub floor: f64,
    pub land: f64,
    pub hop: bool,
    /// The right end of the front row, and how many desks fit in it.
    pub desks_end: f64,
    pub columns: usize,
}

impl Strip {
    /// The middle of a desk, its bottom edge, and its row. Rows take turns being one desk shorter and
    /// half a desk over, so every face shows between the two in front.
    pub fn desk(&self, mut n: usize) -> (f64, f64, usize) {
        let mut row = 0;
        loop {
            let wide = if row % 2 == 1 && self.columns > 1 { self.columns - 1 } else { self.columns };
            if n < wide {
                let over = if row % 2 == 1 && self.columns > 1 { 0.5 } else { 0.0 };
                return (self.desks_end - PITCH * (n as f64 + 0.5 + over), self.floor + ROW * row as f64, row);
            }
            n -= wide;
            row += 1;
        }
    }

    fn scene(&self, desk: usize) -> Scene {
        let (x, y, _) = self.desk(desk);
        Scene { left: self.left, right: self.right, top: self.top, floor: self.floor, land: self.land, seat: x, seat_y: y + crate::art::BEHIND, hop: self.hop }
    }
}

pub struct Worker {
    /// His session. None for the one who strolls when no session is running.
    pid: Option<i32>,
    pub mood: Mood,
    pub desk: usize,
    pub colour: usize,
    walker: Walker,
    /// Seconds until his picture can change, and how long he has waited so far.
    next: f64,
    since: f64,
    leaving: bool,
}

#[derive(Default)]
pub struct Crew {
    pub workers: Vec<Worker>,
}

impl Crew {
    /// Matches the workers to the sessions that are running now.
    pub fn meet(&mut self, sessions: &[Session], strip: &Strip) {
        for w in &mut self.workers {
            let Some(pid) = w.pid else { continue };
            match sessions.iter().find(|s| s.pid == pid) {
                Some(s) => w.mood = s.mood,
                None => (w.leaving, w.mood) = (true, Mood::Idle),
            }
        }
        for s in sessions {
            if self.workers.iter().any(|w| w.pid == Some(s.pid)) {
                continue;
            }
            if let Some(w) = self.workers.iter_mut().find(|w| w.pid.is_none()) {
                (w.pid, w.mood) = (Some(s.pid), s.mood);
            } else if self.workers.len() < MOST {
                self.hire(Some(*s), strip);
            }
        }
        // Somebody always stays.
        if self.workers.iter().all(|w| w.leaving) {
            match self.workers.first_mut() {
                Some(w) => (w.pid, w.leaving) = (None, false),
                None => self.hire(None, strip),
            }
        }
    }

    fn hire(&mut self, s: Option<Session>, strip: &Strip) {
        let free = |taken: &dyn Fn(&Worker) -> usize| (0..MOST).find(|n| !self.workers.iter().any(|w| taken(w) == *n)).unwrap_or(0);
        let desk = free(&|w| w.desk);
        // Session 3 of a job gets the third colour, unless somebody already has it.
        let wish = s.and_then(|s| s.number).map(|n| n - 1).filter(|n| !self.workers.iter().any(|w| w.colour == *n));
        let colour = wish.unwrap_or_else(|| free(&|w| w.colour));
        let x = strip.left + (strip.right - strip.left) * (desk as f64 + 0.5) / MOST as f64;
        let seed = s.map_or(std::process::id(), |s| s.pid as u32);
        self.workers.push(Worker { pid: s.map(|s| s.pid), mood: s.map_or(Mood::Idle, |s| s.mood), desk, colour, walker: Walker::new(x, seed), next: 0.0, since: 0.0, leaving: false });
    }

    /// Moves time on. Gives the new pose of everybody whose picture changes, and the seconds until the next change.
    pub fn tick(&mut self, strip: &Strip, dt: f64, still: bool) -> (Vec<(usize, Pose)>, f64) {
        // Somebody whose session ended walks back to the Dock first, then he is gone.
        self.workers.retain(|w| !(w.leaving && w.walker.on_the_dock()));
        let mut moved = Vec::new();
        for w in &mut self.workers {
            w.since += dt;
            // A little early is fine: it lets several of them change in one go.
            if w.since + 0.02 < w.next {
                continue;
            }
            let pose = w.walker.tick(&strip.scene(w.desk), w.mood, w.since, still);
            (w.since, w.next) = (0.0, pose.next);
            moved.push((w.colour, pose));
        }
        let next = self.workers.iter().map(|w| w.next - w.since).fold(1.0, f64::min);
        (moved, next.max(0.03))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::walker::Frame;
    const S: Strip = Strip { left: 22.0, right: 906.0, top: 78.0, floor: 0.0, land: 962.0, hop: true, desks_end: 1216.0, columns: 3 };

    fn sessions(n: i32, mood: Mood) -> Vec<Session> {
        (1..=n).map(|i| Session { pid: 1000 + i, mood, number: None }).collect()
    }
    fn run(c: &mut Crew, seconds: f64) -> Vec<(usize, Pose)> {
        let mut last = std::collections::BTreeMap::new();
        for _ in 0..(seconds * 12.0) as usize {
            for (n, p) in c.tick(&S, 1.0 / 12.0, false).0 {
                last.insert(n, p);
            }
        }
        last.into_iter().collect()
    }

    #[test]
    fn one_stays_when_nothing_runs() {
        let mut c = Crew::default();
        c.meet(&[], &S);
        assert_eq!(c.workers.len(), 1);
        c.meet(&sessions(1, Mood::Working), &S);
        assert_eq!(c.workers.len(), 1, "he takes the first session himself");
        c.meet(&[], &S);
        run(&mut c, 30.0);
        c.meet(&[], &S);
        assert_eq!((c.workers.len(), c.workers[0].mood), (1, Mood::Idle));
    }

    #[test]
    fn eight_sit_at_their_own_desks_in_their_own_colours() {
        let mut c = Crew::default();
        c.meet(&sessions(12, Mood::Working), &S);
        let p = run(&mut c, 40.0);
        assert_eq!(p.len(), MOST);
        assert!(p.iter().all(|p| matches!(p.1.frame, Frame::Type(_))));
        for (i, a) in p.iter().enumerate() {
            assert!(p[i + 1..].iter().all(|b| (a.1.x - b.1.x).hypot(a.1.y - b.1.y) > 40.0), "nobody shares a seat");
            assert!(a.1.x - PITCH / 2.0 >= S.land, "the way down from the Dock stays clear");
        }
    }

    #[test]
    fn the_ones_that_finish_go_and_the_rest_stay_put() {
        let mut c = Crew::default();
        let mut s = sessions(4, Mood::Working);
        c.meet(&s, &S);
        run(&mut c, 40.0);
        let desk = c.workers[3].desk;
        s.drain(..3);
        for _ in 0..60 {
            c.meet(&s, &S);
            run(&mut c, 1.0);
        }
        assert_eq!((c.workers.len(), c.workers[0].desk), (1, desk));
    }

    #[test]
    fn numbered_sessions_keep_their_colour() {
        let mut c = Crew::default();
        let s = |pid, n| Session { pid, mood: Mood::Idle, number: Some(n) };
        c.meet(&[s(5, 3), s(6, 1), s(7, 3)], &S);
        assert_eq!(c.workers.iter().map(|w| w.colour).collect::<Vec<_>>(), [2, 0, 1]);
    }
}
