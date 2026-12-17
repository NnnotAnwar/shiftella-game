//! What the weather brings in through the door (cosmetic, nothing here touches the sim):
//! who stepped in out of the rain or the snow and when, and the trail of wet (or slushy)
//! footprints they leave from the door that dries over the next game minutes. The art is
//! `render::indoor_weather`; [`super::scene::WorldScene`] steps the trail once per sim step
//! with the people's (un-interpolated) feet and draws it.
//!
//! Time is game minutes counted from the screen's sim steps, so the trail is deterministic
//! for a given night and dries faster at ×2 / ×3 like everything else.

use std::collections::{HashMap, VecDeque};

use macroquad::prelude::*;

use crate::content::Weather;
use crate::map::TILE;
use crate::render::draw::hash;

/// Distance between two prints (world px).
pub const STRIDE: f32 = 0.3 * TILE;
/// Prints one arrival leaves (≈ four tiles from the door, then the soles are dry).
pub const PRINTS_PER_ARRIVAL: u8 = 14;
/// Game minutes until a print has dried away.
pub const DRY_MINUTES: f32 = 40.0;
/// Game minutes until the snow on someone's shoulders has melted.
pub const MELT_MINUTES: f32 = 35.0;
/// Game minutes a closed umbrella keeps dripping.
pub const DRIP_MINUTES: f32 = 30.0;
/// The most prints kept (a full house on a downpour night stays cheap).
pub const MAX_PRINTS: usize = 240;
/// Half the distance between the left and the right foot (world px).
const GAIT: f32 = 3.2;

/// What someone brought in with them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brought {
    Rain,
    Snow,
}

impl Brought {
    /// Tonight's weather as the soles bring it in (fog and clear nights: dry shoes).
    pub fn of(w: Weather) -> Option<Brought> {
        match w {
            Weather::Snow => Some(Brought::Snow),
            w if w.is_wet() => Some(Brought::Rain),
            _ => None,
        }
    }
}

/// One footprint on the floor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Print {
    pub pos: Vec2,
    /// The way she walked (unit).
    pub dir: Vec2,
    /// Game minute it was left.
    pub born: f32,
    /// How wet it was to start with (the first steps off the street are the wettest).
    pub wet: f32,
    pub snow: bool,
}

impl Print {
    /// How wet it still is at `now` (0 = dry, gone).
    pub fn wetness(&self, now: f32) -> f32 {
        let age = (now - self.born).max(0.0);
        let k = (1.0 - age / DRY_MINUTES).clamp(0.0, 1.0);
        // dries slowly at first, then the last of it goes
        self.wet * k.powf(0.7)
    }
}

#[derive(Debug, Clone, Copy)]
struct Walker {
    outside: bool,
    /// Game minute and what they brought, the last time they stepped in from outside.
    arrived: Option<(f32, Option<Brought>)>,
    last: Vec2,
    left: u8,
    right_foot: bool,
}

/// The trail of who came in out of the weather.
#[derive(Debug, Default, Clone)]
pub struct WetTrail {
    walkers: HashMap<(u8, u32), Walker>,
    prints: VecDeque<Print>,
}

impl WetTrail {
    /// One sim step: `hall` the café's floor (world px; outside it is the street / the
    /// doorway), `people` everyone's (key, feet, seated), `now` the game minute, `brought`
    /// what tonight's weather puts on the soles.
    pub fn step(
        &mut self,
        hall: Rect,
        people: impl IntoIterator<Item = ((u8, u32), Vec2, bool)>,
        now: f32,
        brought: Option<Brought>,
    ) {
        let mut seen = Vec::new();
        for (key, feet, seated) in people {
            seen.push(key);
            let inside = hall.contains(feet);
            let w = self.walkers.entry(key).or_insert(Walker {
                outside: !inside,
                arrived: None,
                last: feet,
                left: 0,
                right_foot: false,
            });
            if inside && w.outside {
                // stepped in from outside
                w.arrived = Some((now, brought));
                w.last = feet;
                w.left = if brought.is_some() {
                    PRINTS_PER_ARRIVAL
                } else {
                    0
                };
            }
            w.outside = !inside;
            if !inside || seated || w.left == 0 {
                if seated {
                    w.left = 0;
                }
                continue;
            }
            let d = feet - w.last;
            if d.length() < STRIDE {
                continue;
            }
            let dir = d.normalize();
            let side = vec2(-dir.y, dir.x) * if w.right_foot { GAIT } else { -GAIT };
            let wet = 0.35 + 0.65 * w.left as f32 / PRINTS_PER_ARRIVAL as f32;
            let snow = matches!(w.arrived, Some((_, Some(Brought::Snow))));
            let pos = feet + side;
            if hall.contains(pos) {
                self.prints.push_back(Print {
                    pos,
                    dir,
                    born: now,
                    wet,
                    snow,
                });
            }
            w.last = feet;
            w.right_foot = !w.right_foot;
            w.left -= 1;
        }
        self.walkers.retain(|k, _| seen.contains(k));
        while self
            .prints
            .front()
            .is_some_and(|p| p.wetness(now) <= 0.0 || now < p.born)
        {
            self.prints.pop_front();
        }
        while self.prints.len() > MAX_PRINTS {
            self.prints.pop_front();
        }
    }

    /// The prints still wet at `now`, with their wetness.
    pub fn prints(&self, now: f32) -> impl Iterator<Item = (&Print, f32)> {
        self.prints
            .iter()
            .map(move |p| (p, p.wetness(now)))
            .filter(|(_, k)| *k > 0.01)
    }

    fn since(&self, key: (u8, u32), what: Brought, now: f32) -> Option<f32> {
        match self.walkers.get(&key)?.arrived? {
            (at, Some(b)) if b == what => Some((now - at).max(0.0)),
            _ => None,
        }
    }

    /// Snow still on someone who came in out of the snow (1 → 0 as it melts).
    pub fn snow_on(&self, key: (u8, u32), now: f32) -> f32 {
        self.since(key, Brought::Snow, now)
            .map_or(0.0, |age| (1.0 - age / MELT_MINUTES).clamp(0.0, 1.0))
    }

    /// How much their closed umbrella still drips (1 → 0).
    pub fn drip(&self, key: (u8, u32), now: f32) -> f32 {
        self.since(key, Brought::Rain, now)
            .map_or(0.0, |age| (1.0 - age / DRIP_MINUTES).clamp(0.0, 1.0))
    }

    /// Came in out of the rain tonight (and still has the umbrella with them).
    pub fn came_in_wet(&self, key: (u8, u32)) -> bool {
        matches!(
            self.walkers.get(&key).and_then(|w| w.arrived),
            Some((_, Some(Brought::Rain)))
        )
    }
}

/// Does this guest carry an umbrella? (About half of them; deterministic per guest.)
pub fn carries_umbrella(guest: u32) -> bool {
    hash(guest.wrapping_mul(2_654_435_761) ^ 0x5bd1_e995) % 100 < 55
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hall() -> Rect {
        Rect::new(0.0, TILE, 20.0 * TILE, 10.0 * TILE)
    }

    /// Walks `key` from outside (above the hall) down through the door, `steps` sim steps of
    /// `speed` px, one game minute apart / `per_min` steps.
    fn walk_in(tr: &mut WetTrail, key: (u8, u32), steps: u32, b: Option<Brought>) -> f32 {
        let mut now = 0.0;
        for i in 0..steps {
            let feet = vec2(10.0 * TILE, -1.0 * TILE + i as f32 * 6.0);
            tr.step(hall(), [(key, feet, false)], now, b);
            now += 0.1;
        }
        now
    }

    #[test]
    fn a_wet_arrival_leaves_a_short_trail_inside_the_hall() {
        let mut tr = WetTrail::default();
        let now = walk_in(&mut tr, (1, 7), 200, Some(Brought::Rain));
        let prints: Vec<_> = tr.prints(now).collect();
        assert_eq!(prints.len(), PRINTS_PER_ARRIVAL as usize);
        for (p, k) in &prints {
            assert!(hall().contains(p.pos), "{:?} outside the hall", p.pos);
            assert!(*k > 0.0 && *k <= 1.0);
            assert!(!p.snow);
            assert!(p.dir.y > 0.9, "walking down into the hall");
        }
        // left, right, left: the feet alternate either side of the walk
        let xs: Vec<f32> = prints.iter().map(|(p, _)| p.pos.x - 10.0 * TILE).collect();
        assert!(xs.windows(2).all(|w| w[0].signum() != w[1].signum()));
        // the first steps off the street are the wettest
        assert!(prints[0].0.wet > prints[prints.len() - 1].0.wet);
        // a stride apart
        assert!(
            prints
                .windows(2)
                .all(|w| w[0].0.pos.distance(w[1].0.pos) >= STRIDE - 2.0 * GAIT)
        );
    }

    #[test]
    fn the_prints_dry_and_are_dropped() {
        let mut tr = WetTrail::default();
        let now = walk_in(&mut tr, (1, 7), 200, Some(Brought::Rain));
        let fresh = tr.prints(now).count();
        let half: f32 = tr.prints(now + DRY_MINUTES * 0.5).map(|x| x.1).sum();
        let start: f32 = tr.prints(now).map(|x| x.1).sum();
        assert!(half < start * 0.75 && half > 0.0);
        assert_eq!(tr.prints(now + DRY_MINUTES + 0.1).count(), 0);
        // the next step lets them go
        tr.step(
            hall(),
            [((1, 7), vec2(10.0 * TILE, 5.0 * TILE), true)],
            now + DRY_MINUTES + 1.0,
            Some(Brought::Rain),
        );
        assert!(tr.prints.is_empty(), "{fresh} prints kept after drying");
    }

    #[test]
    fn dry_nights_and_people_already_inside_leave_no_prints() {
        let mut tr = WetTrail::default();
        let now = walk_in(&mut tr, (1, 7), 200, None);
        assert_eq!(tr.prints(now).count(), 0);
        // seen first inside (a loaded save): no arrival, no trail
        let mut tr = WetTrail::default();
        for i in 0..100 {
            let feet = vec2(3.0 * TILE, 2.0 * TILE + i as f32 * 4.0);
            tr.step(
                hall(),
                [((0, 1), feet, false)],
                i as f32 * 0.1,
                Some(Brought::Rain),
            );
        }
        assert_eq!(tr.prints(10.0).count(), 0);
    }

    #[test]
    fn snow_melts_off_the_shoulders_and_umbrellas_stop_dripping() {
        let mut tr = WetTrail::default();
        let now = walk_in(&mut tr, (1, 3), 40, Some(Brought::Snow));
        assert!(tr.snow_on((1, 3), now) > 0.8);
        assert_eq!(tr.drip((1, 3), now), 0.0);
        assert!(tr.prints(now).all(|(p, _)| p.snow));
        assert_eq!(tr.snow_on((1, 3), now + MELT_MINUTES), 0.0);
        let mut tr = WetTrail::default();
        let now = walk_in(&mut tr, (1, 4), 40, Some(Brought::Rain));
        assert!(tr.drip((1, 4), now) > 0.8 && tr.came_in_wet((1, 4)));
        assert_eq!(tr.drip((1, 4), now + DRIP_MINUTES), 0.0);
        assert_eq!(tr.snow_on((1, 4), now), 0.0);
    }

    #[test]
    fn a_full_house_keeps_the_trail_bounded() {
        let mut tr = WetTrail::default();
        let mut now = 0.0;
        for step in 0..600u32 {
            let people: Vec<_> = (0..40u32)
                .map(|g| {
                    let y = -1.0 * TILE + ((step + g * 13) % 120) as f32 * 6.0;
                    ((1, g), vec2((2 + g % 16) as f32 * TILE, y), false)
                })
                .collect();
            tr.step(hall(), people, now, Some(Brought::Rain));
            now += 0.1;
        }
        assert!(tr.prints.len() <= MAX_PRINTS);
        assert!(tr.prints(now).all(|(p, _)| hall().contains(p.pos)));
    }

    #[test]
    fn about_half_the_guests_bring_an_umbrella() {
        let n = (0..1000).filter(|g| carries_umbrella(*g)).count();
        assert!((450..650).contains(&n), "{n}");
        assert_eq!(carries_umbrella(42), carries_umbrella(42));
    }

    /// The live screen: on a rainy night the guests walking in leave prints inside the hall.
    #[test]
    fn guests_walking_in_on_a_rainy_night_leave_prints_in_the_hall() {
        use std::rc::Rc;
        let root = env!("CARGO_MANIFEST_DIR");
        let c = Rc::new(
            crate::content::Content::load(&format!("{root}/assets/data")).expect("content"),
        );
        let i18n = crate::settings::load_i18n(&format!("{root}/assets/i18n")).expect("i18n");
        let loc = crate::settings::Locale::new(&i18n, crate::i18n::Lang::En);
        let mut g = super::super::GameScreen::new_story(&c, "cozy", true);
        g.start_night(&c);
        g.world.skip_prep(&c);
        g.world.weather = Weather::Rain;
        g.set_speed(3);
        let hall = g.scene.hall_rect();
        let mut most = 0;
        for i in 0..6000 {
            // the story's scenes and cards play themselves out
            g.finish_cutscene_now(&c, &loc);
            crate::sim::bot::finish_cutscenes(&mut g.world, &c);
            g.reading.clear();
            g.world.weather = Weather::Rain;
            g.advance(&c, 1.0 / 30.0, Some(&loc));
            g.scene.refresh(&g.world, i as f32 / 30.0, 0.5);
            let now = g.scene.trail_minute();
            let n = g.scene.trail.prints(now).count();
            for (p, _) in g.scene.trail.prints(now) {
                assert!(
                    hall.contains(p.pos),
                    "a print at {:?} outside {hall:?}",
                    p.pos
                );
            }
            most = most.max(n);
            if most >= 2 * PRINTS_PER_ARRIVAL as usize {
                break;
            }
        }
        assert!(
            most >= PRINTS_PER_ARRIVAL as usize,
            "only {most} prints all evening ({} sim steps)",
            g.scene.sim_steps
        );
    }
}
