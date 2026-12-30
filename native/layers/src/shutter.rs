use crate::{Book, HZ, Method, Picture};

/// World-space marks in metres, understood by the route planner and camera.
#[derive(Clone, Copy, Debug)]
pub struct Framing {
    pub subject: [f32; 2],
    pub keeper: [f32; 2],
    pub helper: Option<[f32; 2]>,
    pub camera: [f32; 2],
    pub mirror: Option<[f32; 2]>,
}
impl Framing {
    pub fn platform(book: &Book, method: Method) -> Self {
        let mark = |id: &str| book.platform.places[id].at;
        Self {
            subject: mark("subject"),
            keeper: mark(if method == Method::Reflection {
                "shutter"
            } else {
                "keeper"
            }),
            helper: (method == Method::StandIn).then(|| mark("shutter")),
            camera: mark("camera"),
            mirror: (method == Method::Reflection).then(|| mark("window")),
        }
    }
    /// The normal bisects the directions to the lens and photographer.
    pub fn mirror_yaw(&self, photographer: [f32; 2]) -> Option<f32> {
        let [x, z] = self.mirror?;
        let unit = |[a, b]: [f32; 2]| {
            let len = (a - x).hypot(b - z).max(1e-5);
            [(a - x) / len, (b - z) / len]
        };
        let [a, b] = unit(self.camera);
        let [c, d] = unit(photographer);
        Some((a + c).atan2(b + d))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Gathering,
    Dark,
    Obscured,
    Alarm,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shot {
    Wait(Hold),
    Countdown(u32),
    Flash(Picture),
    Done,
}
#[derive(Clone, Debug)]
pub struct Shoot {
    pub marks: Framing,
    pub method: Method,
    consecutive: u32,
    fired: bool,
}
impl Shoot {
    pub fn start(method: Method, marks: Framing) -> Self {
        Self {
            method,
            marks,
            consecutive: 0,
            fired: false,
        }
    }
    pub fn delay(&self) -> u32 {
        if self.method == Method::Timer { 3 } else { 2 }
    }
    pub fn ready(&self) -> bool {
        self.consecutive > 0 && !self.fired
    }
    /// One simulation step. Missing light, a blocked sightline or a person
    /// walking out of shot cancels a countdown, never the appointment.
    pub fn step(
        &mut self,
        at_marks: bool,
        light: bool,
        alarm: bool,
        visible: impl Fn([f32; 2], [f32; 2]) -> bool,
    ) -> Shot {
        if self.fired {
            return Shot::Done;
        }
        let f = self.marks;
        let hold = if alarm {
            Some(Hold::Alarm)
        } else if !at_marks {
            Some(Hold::Gathering)
        } else if !light {
            Some(Hold::Dark)
        } else if !visible(f.camera, f.subject)
            || match f.mirror {
                None => !visible(f.camera, f.keeper),
                Some(m) => !visible(f.camera, m) || !visible(f.keeper, m) || !visible(f.subject, m),
            }
        {
            Some(Hold::Obscured)
        } else {
            None
        };
        if let Some(reason) = hold {
            self.consecutive = 0;
            return Shot::Wait(reason);
        }
        self.consecutive += 1;
        let frames = self.delay() * HZ;
        if self.consecutive < frames {
            return Shot::Countdown((frames - self.consecutive).div_ceil(HZ));
        }
        self.fired = true;
        Shot::Flash(Picture {
            shutter_fired: true,
            enough_light: light,
            subject_framed: true,
            keeper_framed: true,
            subject_saw_result: visible(f.subject, f.camera),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resumes_after_real_interruption_and_only_fires_once() {
        let book = Book::standard();
        let clear = |_, _| true;
        for method in [Method::Timer, Method::Reflection, Method::StandIn] {
            let marks = Framing::platform(&book, method);
            let mut scene = Shoot::start(method, marks);
            assert_eq!(
                scene.step(false, true, false, clear),
                Shot::Wait(Hold::Gathering)
            );
            for _ in 1..scene.delay() * HZ {
                assert!(matches!(
                    scene.step(true, true, false, clear),
                    Shot::Countdown(_)
                ));
            }
            assert_eq!(
                scene.step(true, false, false, clear),
                Shot::Wait(Hold::Dark)
            );
            assert_eq!(scene.step(true, true, true, clear), Shot::Wait(Hold::Alarm));
            assert_eq!(
                scene.step(true, true, false, |_, _| false),
                Shot::Wait(Hold::Obscured)
            );
            for _ in 1..scene.delay() * HZ {
                assert!(matches!(
                    scene.step(true, true, false, clear),
                    Shot::Countdown(_)
                ));
            }
            assert!(matches!(scene.step(true,true,false,clear),Shot::Flash(p) if p.works()));
            assert_eq!(scene.step(true, true, false, clear), Shot::Done);
        }
    }
    #[test]
    fn mirror_reflects_the_keeper_into_the_camera() {
        let book = Book::standard();
        let f = Framing::platform(&book, Method::Reflection);
        let [mx, mz] = f.mirror.unwrap();
        let yaw = f.mirror_yaw(f.keeper).unwrap();
        let (x, z) = yaw.sin_cos();
        let [a, b] = f.keeper;
        let [u, v] = f.camera;
        let unit = |x: f32, z: f32| [x / x.hypot(z), z / x.hypot(z)];
        let [i, j] = unit(mx - a, mz - b);
        let [rx, rz] = unit(u - mx, v - mz);
        let k = 2. * (x * i + z * j);
        assert!((rx - (i - k * x)).hypot(rz - (j - k * z)) < 1e-5);
        assert!(f.helper.is_none());
    }
}
