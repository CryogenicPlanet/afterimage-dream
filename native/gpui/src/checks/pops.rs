//! Limbs move like limbs: nothing crosses the body between two ticks.
use super::*;
use crate::wardrobe::{CAST, model_id, momentum::Momentum};
use glam::Vec3;

const JOINTS: usize = 33;
/// The most a joint may change speed within one tick, in metres a second. The
/// hands of somebody who flees come close.
const KICK: f32 = 8.5;

#[test]
fn limbs_never_jump() {
    let rack = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
    let mut worst = (0., String::new());
    for (seed, seconds, script) in [
        (SEED, 100, vec![]),
        (613998, 60, vec![(4., "stage('dance')")]),
        (SEED, 12, vec![(0., "ignite(1,2)")]),
        (SEED, 40, vec![(5., "ignite(1,2)"), (20., "extinguish()")]),
        (
            SEED,
            40,
            vec![
                (4., "waterFigure('Mira')"),
                (18., "gather('Mira','garden')"),
            ],
        ),
    ] {
        let mut g = scene(seed);
        let mut last = [None::<[Vec3; JOINTS]>; CAST];
        let mut speed = [[0_f32; JOINTS]; CAST];
        let mut momentum = Momentum::default();
        let mut script = script.into_iter().peekable();
        for tick in 0..60 * seconds {
            let t = tick as f32 / 60.;
            while let Some((_, line)) = script.next_if(|(at, _)| *at <= t) {
                edit(&mut g, line);
            }
            g.tick();
            for i in 0..CAST {
                if !g.alive(i) {
                    last[i] = None;
                    continue;
                }
                let (m, rest) = (&g.people[i], &rack.actors()[model_id(i)].joints);
                let mut pose = rack.sample(i, m, g.time(), g.director.pose());
                momentum.carry(&rack, i, m, g.time(), &mut pose);
                let now: [Vec3; JOINTS] =
                    std::array::from_fn(|j| pose.bones[j].transform_point3(rest[j]));
                if let Some(old) = &last[i] {
                    for j in 0..JOINTS {
                        let fast = now[j].distance(old[j]) * 60.;
                        if fast - speed[i][j] > worst.0 {
                            worst = (
                                fast - speed[i][j],
                                format!("joint {j} of guest {i} at {t:.2} s, {:?}", m.gesture),
                            );
                        }
                        speed[i][j] = fast;
                    }
                }
                last[i] = Some(now);
            }
        }
    }
    assert!(worst.0 < KICK, "{worst:.1?}");
}
