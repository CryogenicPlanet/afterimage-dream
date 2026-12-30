//! A small contract for a three-scene, nonviolent mission. The renderer and
//! movement code supply factual observations, never model-supplied scores.
//! Actor state and edited worlds live in the host's frozen scene snapshots.
mod scenario;
mod service;
mod shutter;
pub use scenario::{Book, Fixture, Place, Resident, Room, SceneStyle};
use serde::{Deserialize, Serialize};
pub use service::duration_seconds;
pub use shutter::{Framing, Hold, Shoot, Shot};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(i32)]
pub enum Depth {
    #[default]
    Hotel = 0,
    Platform = 1,
    Archive = 2,
    /// Personal extraction scenes are outside the portrait contract.
    Memory = 3,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Playing,
    Included,
    Departed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Memory {
    PairedPrints,
    Developed,
    Confided,
    Observed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(i32)]
pub enum Method {
    Timer = 1,
    Reflection = 2,
    StandIn = 3,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Perception {
    ContactSheet,
    Inscription,
    Negative { light_on: bool },
    Confession { by_keeper: bool },
    HiddenPicture { saw_keeper_reveal: bool },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Departure {
    Delay(u32),
    Hold,
    DepartIn(u32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Unchanged,
    Clue,
    Recalled(Memory),
    Imprinted(Method),
    Invited,
    Complete,
    Missed,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub shutter_fired: bool,
    pub enough_light: bool,
    pub subject_framed: bool,
    pub keeper_framed: bool,
    pub subject_saw_result: bool,
}
impl Picture {
    pub fn works(self) -> bool {
        self.shutter_fired
            && self.enough_light
            && self.subject_framed
            && self.keeper_framed
            && self.subject_saw_result
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
struct Exposure {
    depth: i32,
    left: i32,
    front: i32,
    back: i32,
    memory: i32,
    idea: i32,
    invited: i32,
    outcome: i32,
}
unsafe extern "C" {
    fn exposure_new(ticks: i32) -> Exposure;
    fn exposure_step(s: *const Exposure, event: i32, arg: i32) -> Exposure;
}
/// A dialogue or action may complete only in the visit where it started.
/// Re-entering the *same* room or returning to a parent counts as a new visit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visit(u64);
#[derive(Clone, Debug)]
pub struct Contract {
    state: Exposure,
    visit: Visit,
}
pub const HZ: u32 = 30;
impl Contract {
    pub fn new(book: &Book) -> Self {
        // SAFETY: generated C header takes the countdown by value. Its range
        // is checked in Book::read as well as clamped for direct callers.
        let ticks = book.platform.seconds.clamp(1, 3600) * HZ;
        Self {
            state: unsafe { exposure_new(ticks as i32) },
            visit: Visit(1),
        }
    }
    pub fn visit(&self) -> Visit {
        self.visit
    }
    pub fn depth(&self) -> Depth {
        match self.state.depth {
            0 => Depth::Hotel,
            1 => Depth::Platform,
            2 => Depth::Archive,
            _ => unreachable!("invalid layer"),
        }
    }
    pub fn status(&self) -> Outcome {
        match self.state.outcome {
            0 => Outcome::Playing,
            1 => Outcome::Included,
            _ => Outcome::Departed,
        }
    }
    pub fn has_sheet(&self) -> bool {
        self.state.front != 0
    }
    pub fn has_caption(&self) -> bool {
        self.state.back != 0
    }
    pub fn memory(&self) -> Option<Memory> {
        Some(match self.state.memory {
            1 => Memory::PairedPrints,
            2 => Memory::Developed,
            3 => Memory::Confided,
            4 => Memory::Observed,
            _ => return None,
        })
    }
    pub fn idea(&self) -> Option<Method> {
        Some(match self.state.idea {
            1 => Method::Timer,
            2 => Method::Reflection,
            3 => Method::StandIn,
            _ => return None,
        })
    }
    pub fn invited(&self) -> bool {
        self.state.invited != 0
    }
    pub fn platform_seconds(&self) -> Option<u32> {
        u32::try_from(self.state.left).ok().map(|t| t.div_ceil(HZ))
    }
    fn apply(&mut self, op: i32, value: i32) -> Change {
        let old = self.state;
        // SAFETY: same repr(C) as exposure_Exposure, borrowed for one call.
        self.state = unsafe { exposure_step(&self.state, op, value) };
        if self.state == old {
            return Change::Unchanged;
        }
        if old.depth != self.state.depth {
            self.visit.0 += 1;
        }
        if old.outcome != self.state.outcome {
            if self.status() == Outcome::Included {
                return Change::Complete;
            }
            return Change::Missed;
        }
        if old.invited != self.state.invited {
            return Change::Invited;
        }
        if old.memory != self.state.memory {
            return Change::Recalled(self.memory().unwrap());
        }
        if old.idea != self.state.idea {
            return Change::Imprinted(self.idea().unwrap());
        }
        if old.front != self.state.front || old.back != self.state.back {
            return Change::Clue;
        }
        Change::Unchanged
    }
    pub fn enter(&mut self, book: &Book, nearby: &str) -> bool {
        let Some(target) = book.next(self.depth()) else {
            return false;
        };
        if !target.host.eq_ignore_ascii_case(nearby) || self.status() != Outcome::Playing {
            return false;
        }
        let previous = self.visit;
        self.apply(1, self.state.depth + 1);
        self.visit != previous
    }
    pub fn wake(&mut self) -> bool {
        let previous = self.visit;
        self.apply(2, 0);
        self.visit != previous
    }
    pub fn advance(&mut self, ticks: u32) -> Change {
        self.apply(20, ticks.min(i32::MAX as u32) as i32)
    }
    pub fn departure(&mut self, visit: Visit, order: Departure) -> bool {
        if visit != self.visit
            || self.status() != Outcome::Playing
            || self.depth() != Depth::Platform
        {
            return false;
        }
        let (event, seconds) = match order {
            Departure::Delay(n) => (21, n),
            Departure::Hold => (22, 0),
            Departure::DepartIn(n) => (23, n),
        };
        let before = self.state.left;
        self.apply(
            event,
            seconds.saturating_mul(HZ).min(i32::MAX as u32) as i32,
        );
        before != self.state.left
    }
    pub fn perceive(&mut self, visit: Visit, p: Perception) -> Change {
        if visit != self.visit {
            return Change::Unchanged;
        }
        match p {
            Perception::ContactSheet => self.apply(10, 1),
            Perception::Inscription => self.apply(11, 1),
            Perception::Negative { light_on } => self.apply(12, light_on as i32),
            Perception::Confession { by_keeper } => self.apply(13, by_keeper as i32),
            Perception::HiddenPicture { saw_keeper_reveal } => {
                self.apply(14, saw_keeper_reveal as i32)
            }
        }
    }
    pub fn show(&mut self, visit: Visit, method: Method, picture: Picture) -> Change {
        if visit != self.visit || !picture.works() {
            return Change::Unchanged;
        }
        self.apply(24, method as i32)
    }
    /// This signal is emitted by the subject's ambient routine at the hotel.
    /// A player-directed gathering never grants it.
    pub fn invite(&mut self, visit: Visit, unprompted: bool) -> Change {
        if visit != self.visit {
            return Change::Unchanged;
        }
        self.apply(30, unprompted as i32)
    }
    pub fn portrait(&mut self, visit: Visit, picture: Picture) -> Change {
        if visit != self.visit {
            return Change::Unchanged;
        }
        self.apply(31, picture.works() as i32)
    }
    pub fn goal<'a>(&self, book: &'a Book) -> &'a str {
        match self.status() {
            Outcome::Included => return &book.complete,
            Outcome::Departed => return &book.missed,
            _ => {}
        }
        match self.depth() {
            Depth::Hotel if self.idea().is_some() => &book.after,
            Depth::Hotel => &book.objective,
            Depth::Platform if self.idea().is_some() => &book.platform.leave,
            Depth::Platform if self.memory().is_some() => &book.platform.after,
            Depth::Platform => &book.platform.objective,
            Depth::Archive if self.memory().is_some() => &book.archive.leave,
            Depth::Archive if self.has_caption() => &book.archive.missing_front,
            Depth::Archive if self.has_sheet() => &book.archive.missing_back,
            Depth::Archive => &book.archive.objective,
            Depth::Memory => unreachable!("personal visits have no portrait contract"),
        }
    }
}
