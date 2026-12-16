//! Where he is and what he is doing. No Mac code here, so it can be tested on its own.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mood {
    Idle,
    Working,
    Waiting,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Frame {
    Stand,
    Blink,
    Walk(u8),
    Sit,
    Type(u8),
    Wave(u8),
    Hop,
}

/// The places he can stand, in points. `top` is the Dock's top edge, `floor` where the front desks stand.
/// With no room beside the Dock, `hop` is false and the desks stand on the same level he walks on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Scene {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub floor: f64,
    pub land: f64,
    /// His own chair.
    pub seat: f64,
    pub seat_y: f64,
    pub hop: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    pub x: f64,
    pub y: f64,
    pub frame: Frame,
    pub faces_left: bool,
    /// Seconds until the picture can change again.
    pub next: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Top,
    Floor,
    /// 0 is the Dock's edge, 1 is the floor.
    Hop(f64),
}

const STROLL: f64 = 26.0;
const HURRY: f64 = 70.0;
const STEP: f64 = 1.0 / 12.0;
const SLOW: f64 = 0.25;
/// He climbs on his chair to wave, so his face clears the screen.
const CLIMB: f64 = 14.0;

pub struct Walker {
    x: f64,
    /// Only used on the floor, where the desks stand in rows.
    y: f64,
    /// Where he stands when motion is turned off.
    home: f64,
    place: Place,
    faces_left: bool,
    target: f64,
    rest: f64,
    sits: bool,
    clock: f64,
    gait: f64,
    seed: u32,
    mood: Mood,
}

impl Walker {
    pub fn new(x: f64, seed: u32) -> Self {
        // Spread out, so neighbouring process numbers do not walk in step.
        let seed = seed.wrapping_mul(2_654_435_761) | 1;
        Walker { x, y: 0.0, home: x, place: Place::Top, faces_left: false, target: x, rest: 0.0, sits: false, clock: 0.0, gait: 0.0, seed, mood: Mood::Idle }
    }

    pub fn on_the_dock(&self) -> bool {
        self.place == Place::Top
    }

    fn chance(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        f64::from(self.seed) / f64::from(u32::MAX)
    }

    /// Walks towards a spot. True once he is there.
    fn go(&mut self, to: (f64, f64), speed: f64, dt: f64) -> bool {
        let (dx, dy) = (to.0 - self.x, to.1 - self.y);
        let gap = dx.hypot(dy);
        if gap <= speed * dt {
            (self.x, self.y) = to;
            return true;
        }
        self.faces_left = dx < 0.0;
        self.x += speed * dt * dx / gap;
        self.y += speed * dt * dy / gap;
        self.gait += speed * dt;
        false
    }

    fn pose(&self, s: &Scene, frame: Frame, next: f64) -> Pose {
        let (x, y) = match self.place {
            Place::Top => (self.x, s.top),
            Place::Floor => (self.x, self.y),
            Place::Hop(t) => {
                let lift = 4.0 * t * (1.0 - t) * 26.0;
                (s.right + (s.land - s.right) * t, s.top + (s.floor - s.top) * t + lift)
            }
        };
        Pose { x, y, frame, faces_left: self.faces_left, next }
    }

    fn walking(&self) -> Frame {
        Frame::Walk(((self.gait / 5.0) as u32 % 4) as u8)
    }

    /// Moves time on by `dt` seconds. `still` is for people who turned motion off: he is simply where he belongs.
    pub fn tick(&mut self, s: &Scene, mood: Mood, dt: f64, still: bool) -> Pose {
        let dt = dt.clamp(0.0, 0.5);
        self.clock += dt;
        if self.mood != mood {
            self.mood = mood;
            self.clock = 0.0;
        }
        if self.place == Place::Top {
            self.x = self.x.min(s.right);
            self.y = s.top;
        }
        if still {
            let at_desk = mood == Mood::Working;
            self.place = if at_desk { Place::Floor } else { Place::Top };
            (self.x, self.y) = if at_desk { (s.seat, s.seat_y) } else { (self.home.clamp(s.left, s.right), s.top) };
            self.faces_left = false;
            let frame = match mood {
                Mood::Idle => Frame::Stand,
                Mood::Working => Frame::Type(0),
                Mood::Waiting => Frame::Wave(0),
            };
            return self.pose(s, frame, 1.0);
        }
        // A hop is always finished, whatever he wants to do next.
        if let Place::Hop(t) = self.place {
            let down = mood != Mood::Idle;
            let t = t + if down { dt } else { -dt } / 0.5;
            self.faces_left = !down;
            if t >= 1.0 {
                self.place = Place::Floor;
                (self.x, self.y) = (s.land, s.floor);
            } else if t <= 0.0 {
                self.place = Place::Top;
                self.x = s.right;
                self.target = s.left;
            } else {
                self.place = Place::Hop(t);
            }
            return self.pose(s, Frame::Hop, STEP);
        }
        match mood {
            Mood::Waiting => {
                // Waves for 3 seconds, then stands for 5, so a long wait is not a frantic one.
                let t = self.clock % 8.0;
                let frame = if t < 3.0 { Frame::Wave((t * 4.0) as u8 % 2) } else { Frame::Stand };
                let mut pose = self.pose(s, frame, SLOW);
                if self.place == Place::Floor && (self.x, self.y) == (s.seat, s.seat_y) {
                    pose.y += CLIMB;
                }
                pose
            }
            Mood::Working => {
                self.rest = 0.0;
                if self.place == Place::Top {
                    if self.go((s.right, s.top), HURRY, dt) {
                        self.place = if s.hop { Place::Hop(0.0) } else { Place::Floor };
                    }
                    return self.pose(s, self.walking(), STEP);
                }
                if self.go((s.seat, s.seat_y), HURRY, dt) {
                    self.faces_left = false;
                    // Types in bursts, with a short pause between them.
                    let t = self.clock % 6.0;
                    let hand = if t < 4.5 { (self.clock * 4.0) as u32 % 2 } else { 0 };
                    return self.pose(s, Frame::Type(hand as u8), SLOW);
                }
                self.pose(s, self.walking(), STEP)
            }
            Mood::Idle => {
                if self.place == Place::Floor {
                    if self.go((s.land, s.floor), STROLL * 1.5, dt) {
                        self.place = if s.hop { Place::Hop(1.0) } else { Place::Top };
                        self.target = s.left + (s.right - s.left) * self.chance();
                    }
                    return self.pose(s, self.walking(), STEP);
                }
                if self.rest > 0.0 {
                    self.rest -= dt;
                    let frame = if self.sits {
                        Frame::Sit
                    } else if self.clock % 3.0 < 0.25 {
                        Frame::Blink
                    } else {
                        Frame::Stand
                    };
                    return self.pose(s, frame, SLOW);
                }
                self.target = self.target.clamp(s.left, s.right);
                if self.go((self.target, s.top), STROLL, dt) {
                    self.rest = 2.0 + 5.0 * self.chance();
                    self.sits = self.chance() < 0.35;
                    if self.sits {
                        self.rest *= 3.0;
                    }
                    // Anywhere on the Dock, so a whole crew does not walk in a bunch.
                    self.target = s.left + (s.right - s.left) * self.chance();
                }
                self.pose(s, self.walking(), STEP)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: Scene = Scene { left: 20.0, right: 900.0, top: 81.0, floor: 0.0, land: 950.0, seat: 1030.0, seat_y: 40.0, hop: true };

    fn run(w: &mut Walker, s: &Scene, mood: Mood, seconds: f64) -> Vec<Pose> {
        (0..(seconds / STEP) as usize).map(|_| w.tick(s, mood, STEP, false)).collect()
    }

    #[test]
    fn strolls_both_ways_and_stays_on_the_dock() {
        let mut w = Walker::new(450.0, 7);
        let p = run(&mut w, &S, Mood::Idle, 400.0);
        assert!(p.iter().all(|p| p.y == S.top && p.x >= S.left && p.x <= S.right));
        assert!(p.iter().any(|p| p.faces_left) && p.iter().any(|p| !p.faces_left));
        assert!(p.iter().any(|p| p.x > 700.0) && p.iter().any(|p| p.x < 220.0));
    }

    #[test]
    fn goes_to_the_desk_and_comes_back() {
        let mut w = Walker::new(450.0, 7);
        let last = *run(&mut w, &S, Mood::Working, 30.0).last().unwrap();
        assert!(matches!(last.frame, Frame::Type(_)));
        assert_eq!((last.x, last.y, last.faces_left), (S.seat, S.seat_y, false));
        let last = *run(&mut w, &S, Mood::Idle, 30.0).last().unwrap();
        assert_eq!(last.y, S.top);
    }

    #[test]
    fn never_jumps_further_than_a_step() {
        let mut w = Walker::new(450.0, 3);
        let mut p = run(&mut w, &S, Mood::Idle, 5.0);
        for (mood, t) in [(Mood::Working, 9.0), (Mood::Idle, 1.0), (Mood::Working, 14.0), (Mood::Waiting, 5.0), (Mood::Idle, 9.0)] {
            p.extend(run(&mut w, &S, mood, t));
        }
        for q in p.windows(2) {
            assert!((q[1].x - q[0].x).abs() < 14.0, "{:?} to {:?}", q[0], q[1]);
            assert!((q[1].y - q[0].y).abs() < 34.0, "{:?} to {:?}", q[0], q[1]);
        }
    }

    #[test]
    fn waves_where_he_is() {
        let mut w = Walker::new(450.0, 7);
        run(&mut w, &S, Mood::Working, 30.0);
        let p = run(&mut w, &S, Mood::Waiting, 8.0);
        assert!(matches!(p[0].frame, Frame::Wave(_)), "he waves at once");
        assert!(p.iter().any(|p| matches!(p.frame, Frame::Wave(_))));
        assert!(p.iter().all(|p| p.x == S.seat && p.y == S.seat_y + CLIMB));
    }

    #[test]
    fn works_on_the_dock_when_there_is_no_room_beside_it() {
        let s = Scene { right: 700.0, floor: S.top, land: 700.0, seat: 800.0, seat_y: S.top, hop: false, ..S };
        let mut w = Walker::new(450.0, 7);
        let p = run(&mut w, &s, Mood::Working, 30.0);
        assert!(p.iter().all(|p| p.y == s.top) && p.last().unwrap().x == s.seat);
    }

    #[test]
    fn stays_still_with_reduced_motion() {
        let mut w = Walker::new(450.0, 7);
        let a = w.tick(&S, Mood::Idle, 1.0, true);
        let b = w.tick(&S, Mood::Idle, 1.0, true);
        assert_eq!(a, b);
        assert_eq!(w.tick(&S, Mood::Working, 1.0, true).x, S.seat);
    }

    #[test]
    fn a_smaller_dock_brings_him_back_on_it() {
        let mut w = Walker::new(450.0, 7);
        run(&mut w, &S, Mood::Idle, 60.0);
        let s = Scene { right: 300.0, land: 350.0, seat: 430.0, ..S };
        let p = run(&mut w, &s, Mood::Idle, 60.0);
        assert!(p.last().unwrap().x <= s.right);
    }
}
