//! A person's look (`PersonLook`), poses and emotes — plain data, no drawing.
//!
//! `PersonLook::random(seed, staff)` is deterministic: the same seed always
//! gives the same person (handy for saves and the network).

use macroquad::prelude::*;

/// Where a person faces (3/4 front view: `Down` = towards the camera).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Facing {
    #[default]
    Down,
    Up,
    Left,
    Right,
}

impl Facing {
    /// Direction from a movement vector (world coordinates, y down).
    pub fn from_dir(d: Vec2) -> Facing {
        if d.x.abs() > d.y.abs() {
            if d.x > 0.0 {
                Facing::Right
            } else {
                Facing::Left
            }
        } else if d.y < 0.0 {
            Facing::Up
        } else {
            Facing::Down
        }
    }
}

/// What a person is doing. `Carry` — walking with a tray (legs step).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pose {
    #[default]
    Idle,
    Walk,
    Sit,
    Carry,
    Work,
    /// Standing, taking an order: the notepad held up at the chest in one hand, the pen
    /// moving in the other (drawn in profile; seen from the front it reads as `Idle`).
    Order,
}

/// Where and how a person stands this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PersonPose {
    /// Point between the feet, world pixels. For `Sit` see `sit_anchor`.
    pub feet: Vec2,
    pub facing: Facing,
    pub pose: Pose,
    /// Animation time in seconds (may be shared by everyone — the phases differ).
    pub t: f32,
}

/// The small life of a person in the café, beyond the pose (render-only, staged by the game
/// screen; see `person::draw_person_life`). Cutscenes, polaroids and menus don't use it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Life {
    /// The action clock (s): the walk cycle, work hands and the gestures below. It stops
    /// while the game is paused, so nobody walks on the spot or sips in a frozen frame;
    /// breathing and blinking keep `PersonPose::t`.
    pub act: f32,
    /// A seated guest's order on the table (profile sitters only): sips and bites.
    pub order: Option<TableOrder>,
    /// A seated guest glances about now and then (to the room, at the tablemate).
    pub glances: bool,
    /// What a seated guest does between sips (a phone, a book, chin on hand, dozing).
    pub pastime: SeatPastime,
}

impl Life {
    /// No gestures; the action clock = the animation time.
    pub fn plain(t: f32) -> Self {
        Self {
            act: t,
            order: None,
            glances: false,
            pastime: SeatPastime::None,
        }
    }
}

/// What a seated guest does with their hands between sips (render-only: picked from the
/// look's seed and the hour, never from the sim's random numbers).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SeatPastime {
    /// Hands on the knees, the order in front of them.
    #[default]
    None,
    /// Scrolling a phone (its screen lights the face at night).
    Phone,
    /// Reading a book.
    Book,
    /// An elbow towards the table, the chin in the hand.
    ChinOnHand,
    /// Late in the night: the head nods forward, eyes shut (no sips meanwhile).
    Doze,
}

impl SeatPastime {
    /// A seated guest's pastime: fixed per person (`seed`) for the visit, and as the night
    /// gets late (`late` 0 before ~02:30 … 1 at ~05:00) more and more of them doze off.
    /// Deterministic and render-only.
    pub fn pick(seed: u64, late: f32) -> SeatPastime {
        let mut z = seed ^ 0x5eed_9a57_1e00_0001;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        let a = (z & 0xffff) as f32 / 65535.0;
        let b = ((z >> 16) & 0xffff) as f32 / 65535.0;
        if b < late.clamp(0.0, 1.0) * 0.55 {
            return SeatPastime::Doze;
        }
        match a {
            x if x < 0.22 => SeatPastime::None,
            x if x < 0.55 => SeatPastime::Phone,
            x if x < 0.75 => SeatPastime::Book,
            _ => SeatPastime::ChinOnHand,
        }
    }
}

/// What stands on the table in front of a seated guest (world px: its bottom point).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TableOrder {
    pub at: Vec2,
    pub kind: OrderKind,
}

/// A drink is lifted to the mouth (the table shows none meanwhile, see
/// `person::seat_gesture`); food stays on its plate, a bite goes up on a fork / spoon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OrderKind {
    /// `heat` 0 (cold) … 1 (just served): the steam over the cup. `glyph` — Karolina's own
    /// cup (drawn as on the table), else the small café cup.
    Drink {
        heat: f32,
        glyph: Option<super::handson::CupGlyph>,
    },
    /// `spoon`: soup (a spoon), else a bite of pastry / a plate.
    Food { spoon: bool },
}

/// Speech-bubble icon over the head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Emote {
    Coffee,
    Heart,
    Zzz,
    Angry,
    Note,
    Music,
    Exclamation,
    Money,
    /// "Perfect!" — a golden sparkle burst (match tier perfect, §3.5).
    Sparkle,
    /// A content little smile (okay serve, a greeting).
    Smile,
    /// A warm heart in an amber glow (comforting moments: the blanket, candles).
    WarmHeart,
    /// Sleepy: a crescent moon with a tiny star (drowsy, not yet asleep — `Zzz` is asleep).
    Sleepy,
    /// Hums along to a liked record: a spinning vinyl with a note.
    LikedRecord,
}

impl Emote {
    pub const ALL: [Emote; 13] = [
        Emote::Coffee,
        Emote::Heart,
        Emote::Zzz,
        Emote::Angry,
        Emote::Note,
        Emote::Music,
        Emote::Exclamation,
        Emote::Money,
        Emote::Sparkle,
        Emote::Smile,
        Emote::WarmHeart,
        Emote::Sleepy,
        Emote::LikedRecord,
    ];
}

/// Facial expression (for dialogue portraits; same names as in the content data).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Expression {
    #[default]
    Neutral,
    Smile,
    Sad,
    Surprised,
    Thinking,
    Laugh,
    Tired,
    /// Waiting too long: brows drawn in, a tight flat-down mouth (the café's live faces; see
    /// `screens::game` for when a guest wears it).
    Impatient,
}

impl Expression {
    pub const ALL: [Expression; 8] = [
        Expression::Neutral,
        Expression::Smile,
        Expression::Sad,
        Expression::Surprised,
        Expression::Thinking,
        Expression::Laugh,
        Expression::Tired,
        Expression::Impatient,
    ];

    /// Parses a name from data (`"smile"`, `"Smile"`); unknown → `Neutral`.
    pub fn from_name(name: &str) -> Expression {
        match name.to_ascii_lowercase().as_str() {
            "smile" => Expression::Smile,
            "sad" => Expression::Sad,
            "surprised" => Expression::Surprised,
            "thinking" => Expression::Thinking,
            "laugh" => Expression::Laugh,
            "tired" => Expression::Tired,
            "impatient" => Expression::Impatient,
            _ => Expression::Neutral,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HairStyle {
    Buzz,
    Short,
    Side,
    Bob,
    Long,
    Ponytail,
    Bun,
    Curly,
    Bald,
    /// A long bob (a "lob"): a bob that reaches past the jaw, a soft side-swept fringe.
    LongBob,
}

impl HairStyle {
    /// Random guests pick from the first 8 (not `Bald`, not `LongBob`: a lob is Kseniia's, and
    /// keeping it out leaves every random look as it was).
    pub const ALL: [HairStyle; 10] = [
        HairStyle::Buzz,
        HairStyle::Short,
        HairStyle::Side,
        HairStyle::Bob,
        HairStyle::Long,
        HairStyle::Ponytail,
        HairStyle::Bun,
        HairStyle::Curly,
        HairStyle::Bald,
        HairStyle::LongBob,
    ];
}

/// Cut of the top: changes the silhouette (a longer coat, a hoodie's hood, a shirt collar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopStyle {
    Tee,
    Sweater,
    Hoodie,
    Shirt,
    Cardigan,
    Jacket,
    Coat,
    Scrubs,
    /// An oversized blazer with paint stains (Kseniia, the art-studio manager).
    Blazer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accessory {
    None,
    Glasses,
    Scarf,
    Beanie,
    Headphones,
    Earrings,
    FlatCap,
    Hat,
    Hairclip,
    /// A small Shiftella logo on the chest (hoodie / sweater).
    ShiftellaLogo,
    /// Kseniia's set: a bridge piercing between the brows, a ring low on the nose, a labret
    /// under the lower lip and one small ring in one ear — worn with dark lipstick.
    Piercings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacialHair {
    None,
    Stubble,
    Mustache,
    Beard,
}

/// A person's overall tone: normal, "memory" (warm sepia) or "faded" (the 3:33 guest).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Memory,
    Faded,
}

/// The look. All colours are base colours (before lighting).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PersonLook {
    pub skin: Color,
    pub hair: Color,
    pub hair_style: HairStyle,
    pub top: Color,
    pub top_style: TopStyle,
    pub bottom: Color,
    pub accessory: Accessory,
    /// Accessory colour (scarf, hat, glasses).
    pub accent: Color,
    pub facial_hair: FacialHair,
    /// The staff's indigo apron with the Shiftella badge.
    pub apron: bool,
    /// Height scale, ~0.9…1.08 (1.0 ≈ 1.3 tiles).
    pub height: f32,
    /// Elderly: crow's feet, slightly stooped.
    pub elder: bool,
    pub tone: Tone,
    /// Animation phase offset (blinking, breathing), 0..1 — so a crowd doesn't blink in unison.
    pub phase: f32,
    /// Not a person but the @shiftella_bot avatar (a small indigo robot).
    pub bot: bool,
    /// Slightly tired eyes (shadows under the eyes, heavier lids) with any expression.
    pub tired: bool,
}

const SKINS: [u32; 9] = [
    0xf7dcc8, 0xf0c6a6, 0xe3ad88, 0xd09872, 0xb67c58, 0x9a6444, 0x7d4c33, 0x5e3826, 0xf3d1b8,
];
const HAIRS: [u32; 9] = [
    0x2a1f22, 0x3e2a24, 0x5b3b2a, 0x8a5a36, 0xc79e68, 0xe2c99c, 0xa4462f, 0x8d8899, 0x4a3530,
];
const HAIRS_DYED: [u32; 3] = [0x8f7cf0, 0x3f9494, 0xd77fa6];
const TOPS: [u32; 14] = [
    0x3f8a8c, 0xc79a3e, 0xb5603f, 0x7f9a6a, 0xe8dcc6, 0x34406b, 0x7b4f8e, 0xd97a6a, 0x5b6f9a,
    0x9a5a6e, 0x4d6b57, 0xd6b8e0, 0x6d7891, 0xa8794f,
];
const STAFF_TOPS: [u32; 4] = [0xefe9f7, 0xe8dcc6, 0xd7d3ea, 0xf4efe6];
const BOTTOMS: [u32; 7] = [
    0x34406b, 0x2d2b3a, 0x5a4636, 0x4d5a3e, 0x3b4a6b, 0x6b5a4a, 0x24222e,
];
const ACCENTS: [u32; 8] = [
    0xc79a3e, 0xb5603f, 0x3f8a8c, 0x7b4f8e, 0xd97a6a, 0x6366f1, 0xe8dcc6, 0x9a5a6e,
];

/// A simple deterministic generator (splitmix64).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[(self.next() % items.len() as u64) as usize]
    }
    fn chance(&mut self, p: f32) -> bool {
        self.f() < p
    }
}

fn hex(c: u32) -> Color {
    Color::from_hex(c)
}

impl PersonLook {
    /// A random but, for a given `seed`, always identical look.
    /// `staff` — in an apron, a light top, a neater haircut.
    pub fn random(seed: u64, staff: bool) -> PersonLook {
        let mut r = Rng(seed ^ 0x5eed_cafe_u64.wrapping_mul(0x1000_0001));
        r.next();
        let elder = !staff && r.chance(0.14);
        let skin = hex(r.pick(&SKINS));
        let hair = if elder {
            hex(r.pick(&[0x8d8899, 0xc9c4cf, 0xe4e0e8, 0x6e6773]))
        } else if r.chance(0.1) {
            hex(r.pick(&HAIRS_DYED))
        } else {
            hex(r.pick(&HAIRS))
        };
        let hair_style = if elder {
            r.pick(&[
                HairStyle::Short,
                HairStyle::Bun,
                HairStyle::Curly,
                HairStyle::Bald,
                HairStyle::Bob,
            ])
        } else {
            r.pick(&HairStyle::ALL[..8])
        };
        let top_style = if staff {
            r.pick(&[TopStyle::Shirt, TopStyle::Tee, TopStyle::Sweater])
        } else {
            r.pick(&[
                TopStyle::Tee,
                TopStyle::Sweater,
                TopStyle::Hoodie,
                TopStyle::Shirt,
                TopStyle::Cardigan,
                TopStyle::Jacket,
                TopStyle::Coat,
            ])
        };
        let top = if staff {
            hex(r.pick(&STAFF_TOPS))
        } else {
            hex(r.pick(&TOPS))
        };
        let accessory = if staff {
            r.pick(&[
                Accessory::None,
                Accessory::None,
                Accessory::Glasses,
                Accessory::Hairclip,
                Accessory::Earrings,
            ])
        } else {
            r.pick(&[
                Accessory::None,
                Accessory::None,
                Accessory::Glasses,
                Accessory::Scarf,
                Accessory::Beanie,
                Accessory::Headphones,
                Accessory::Earrings,
                Accessory::FlatCap,
                Accessory::Hairclip,
            ])
        };
        let facial_hair = if matches!(
            hair_style,
            HairStyle::Buzz | HairStyle::Short | HairStyle::Bald
        ) && r.chance(0.35)
        {
            r.pick(&[FacialHair::Stubble, FacialHair::Mustache, FacialHair::Beard])
        } else {
            FacialHair::None
        };
        PersonLook {
            skin,
            hair,
            hair_style,
            top,
            top_style,
            bottom: hex(r.pick(&BOTTOMS)),
            accessory,
            accent: hex(r.pick(&ACCENTS)),
            facial_hair,
            apron: staff,
            height: 0.92 + r.f() * 0.15 - if elder { 0.03 } else { 0.0 },
            elder,
            tone: Tone::Normal,
            phase: r.f(),
            bot: false,
            tired: false,
        }
    }

    /// The ready-made story characters. An unknown id → a deterministic random guest.
    ///
    /// Ids: `grandma_lida`, `mirek`, `hana`, `guest_333`, `vera`, `filip`, `radek`,
    /// `lori`, `player`, `shiftella_bot`. The `guest_` prefix may be left out or added.
    pub fn preset(id: &str) -> PersonLook {
        let base = |seed: u64| PersonLook::random(seed, false);
        let id = id.strip_prefix("guest_").unwrap_or(id);
        match id {
            "grandma_lida" | "lida" => PersonLook {
                skin: hex(0xf0c6a6),
                hair: hex(0xe8e3ec),
                hair_style: HairStyle::Bun,
                top: hex(0x7b4f8e),
                top_style: TopStyle::Cardigan,
                bottom: hex(0x4a3550),
                accessory: Accessory::Glasses,
                accent: hex(0xc79a3e),
                facial_hair: FacialHair::None,
                apron: false,
                height: 0.93,
                elder: true,
                tone: Tone::Memory,
                phase: 0.21,
                bot: false,
                tired: false,
            },
            "mirek" => PersonLook {
                skin: hex(0xe3ad88),
                hair: hex(0xb9b4c0),
                hair_style: HairStyle::Short,
                top: hex(0x6b5a3e),
                top_style: TopStyle::Jacket,
                bottom: hex(0x2d2b3a),
                accessory: Accessory::FlatCap,
                accent: hex(0x5a4636),
                facial_hair: FacialHair::Mustache,
                apron: false,
                height: 0.97,
                elder: true,
                tone: Tone::Normal,
                phase: 0.63,
                bot: false,
                tired: false,
            },
            "hana" => PersonLook {
                skin: hex(0xd09872),
                hair: hex(0x3e2a24),
                hair_style: HairStyle::Ponytail,
                top: hex(0x5aa6a8),
                top_style: TopStyle::Scrubs,
                bottom: hex(0x4b8f93),
                accessory: Accessory::None,
                accent: hex(0xe8dcc6),
                facial_hair: FacialHair::None,
                apron: false,
                height: 0.99,
                elder: false,
                tone: Tone::Normal,
                phase: 0.37,
                bot: false,
                tired: false,
            },
            "333" => PersonLook {
                skin: hex(0xe6d2c2),
                hair: hex(0x4a4650),
                hair_style: HairStyle::Short,
                top: hex(0x6f6e78),
                top_style: TopStyle::Coat,
                bottom: hex(0x3a3942),
                accessory: Accessory::Hat,
                accent: hex(0x3c3b45),
                facial_hair: FacialHair::None,
                apron: false,
                height: 1.04,
                elder: false,
                tone: Tone::Faded,
                phase: 0.333,
                bot: false,
                tired: false,
            },
            "vera" => PersonLook {
                skin: hex(0xf3d1b8),
                hair: hex(0xcfc9d6),
                hair_style: HairStyle::Curly,
                top: hex(0xb86b7f),
                top_style: TopStyle::Cardigan,
                bottom: hex(0x4a3550),
                accessory: Accessory::Glasses,
                accent: hex(0x9a7a3e),
                facial_hair: FacialHair::None,
                apron: false,
                height: 0.9,
                elder: true,
                tone: Tone::Normal,
                phase: 0.81,
                bot: false,
                tired: false,
            },
            "filip" => PersonLook {
                skin: hex(0xf0c6a6),
                hair: hex(0x5b3b2a),
                hair_style: HairStyle::Curly,
                top: hex(0x3f5f8a),
                top_style: TopStyle::Hoodie,
                bottom: hex(0x2d2b3a),
                accessory: Accessory::Headphones,
                accent: hex(0xc79a3e),
                facial_hair: FacialHair::None,
                apron: false,
                height: 1.05,
                elder: false,
                tone: Tone::Normal,
                phase: 0.12,
                bot: false,
                tired: false,
            },
            "radek" => PersonLook {
                skin: hex(0xb67c58),
                hair: hex(0x5a5058),
                hair_style: HairStyle::Buzz,
                top: hex(0x2f3b5f),
                top_style: TopStyle::Jacket,
                bottom: hex(0x24222e),
                accessory: Accessory::None,
                accent: hex(0xe0a53a),
                facial_hair: FacialHair::Beard,
                apron: false,
                height: 1.03,
                elder: false,
                tone: Tone::Normal,
                phase: 0.55,
                bot: false,
                tired: false,
            },
            "lori" => PersonLook {
                skin: hex(0xe3ad88),
                hair: hex(0xa4462f),
                hair_style: HairStyle::Long,
                top: hex(0xb5603f),
                top_style: TopStyle::Jacket,
                bottom: hex(0x34406b),
                accessory: Accessory::Beanie,
                accent: hex(0xc79a3e),
                facial_hair: FacialHair::None,
                apron: false,
                height: 0.96,
                elder: false,
                tone: Tone::Normal,
                phase: 0.47,
                bot: false,
                tired: false,
            },
            // Karolina, Lida's granddaughter: chestnut ponytail, cream sweater
            "player" => PersonLook {
                skin: hex(0xe3ad88),
                hair: hex(0x5b3b2a),
                hair_style: HairStyle::Ponytail,
                top: hex(0xe8dcc6),
                top_style: TopStyle::Sweater,
                bottom: hex(0x34406b),
                accessory: Accessory::None,
                accent: hex(0x6366f1),
                facial_hair: FacialHair::None,
                apron: true,
                height: 1.0,
                elder: false,
                tone: Tone::Normal,
                phase: 0.0,
                bot: false,
                tired: false,
            },
            // Anwar — a regular, the developer of the Shiftella app (in his late twenties)
            "anwar" => PersonLook {
                skin: hex(0xd09872),
                hair: hex(0x251c22),
                hair_style: HairStyle::Short,
                top: hex(0x2f2c72),
                top_style: TopStyle::Hoodie,
                bottom: hex(0x2d2b3a),
                accessory: Accessory::None,
                accent: hex(0x6366f1),
                facial_hair: FacialHair::Stubble,
                apron: false,
                height: 1.02,
                elder: false,
                tone: Tone::Normal,
                phase: 0.71,
                bot: false,
                tired: true,
            },
            // Kseniia — a cameo guest, the art-studio manager (34): copper-red hair in a long
            // bob, an oversized paint-stained blazer, piercings and dark lipstick
            // (`Accessory::Piercings`)
            "kseniia" => PersonLook {
                skin: hex(0xf0c6a6),
                hair: hex(0xb4532a),
                hair_style: HairStyle::LongBob,
                top: hex(0x4b4456),
                top_style: TopStyle::Blazer,
                bottom: hex(0x24222e),
                accessory: Accessory::Piercings,
                accent: hex(0xe6e3ee),
                facial_hair: FacialHair::None,
                apron: false,
                height: 0.98,
                elder: false,
                tone: Tone::Normal,
                phase: 0.27,
                bot: false,
                tired: false,
            },
            "shiftella_bot" | "bot" => PersonLook {
                bot: true,
                height: 0.8,
                phase: 0.5,
                ..base(0x0b07)
            },
            other => base(other.bytes().fold(1469598103934665603u64, |h, b| {
                (h ^ b as u64).wrapping_mul(1099511628211)
            })),
        }
    }

    /// All story preset ids.
    pub const PRESETS: [&'static str; 12] = [
        "grandma_lida",
        "mirek",
        "hana",
        "guest_333",
        "vera",
        "filip",
        "radek",
        "lori",
        "player",
        "anwar",
        "kseniia",
        "shiftella_bot",
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seat_pastimes_are_stable_varied_and_sleepier_late() {
        let count = |late: f32, p: SeatPastime| {
            (0..400u64).filter(|&s| SeatPastime::pick(s, late) == p).count()
        };
        // the same guest keeps the same pastime (no flicker frame to frame)
        for seed in 0..100 {
            assert_eq!(SeatPastime::pick(seed, 0.3), SeatPastime::pick(seed, 0.3));
        }
        // before 02:30 nobody dozes, and every pastime shows up in a crowd
        assert_eq!(count(0.0, SeatPastime::Doze), 0);
        for p in [
            SeatPastime::None,
            SeatPastime::Phone,
            SeatPastime::Book,
            SeatPastime::ChinOnHand,
        ] {
            assert!(count(0.0, p) > 30, "{p:?}");
        }
        // towards dawn about half of them nod off, never everyone
        let dozing = count(1.0, SeatPastime::Doze);
        assert!((150..=280).contains(&dozing), "{dozing}");
        assert!(count(0.5, SeatPastime::Doze) < dozing);
        // whoever dozes at 03:00 still dozes at 04:00
        for seed in 0..400 {
            if SeatPastime::pick(seed, 0.4) == SeatPastime::Doze {
                assert_eq!(SeatPastime::pick(seed, 0.8), SeatPastime::Doze);
            }
        }
    }

    #[test]
    fn random_look_is_deterministic() {
        for seed in 0..50 {
            assert_eq!(
                PersonLook::random(seed, false),
                PersonLook::random(seed, false)
            );
            assert_eq!(
                PersonLook::random(seed, true),
                PersonLook::random(seed, true)
            );
        }
    }

    #[test]
    fn random_looks_are_diverse() {
        let looks: Vec<_> = (0..60).map(|s| PersonLook::random(s, false)).collect();
        let styles: std::collections::HashSet<_> =
            looks.iter().map(|l| l.hair_style as u8).collect();
        assert!(styles.len() >= 6, "hair styles: {}", styles.len());
        let mut skins: Vec<u32> = looks.iter().map(|l| (l.skin.r * 255.0) as u32).collect();
        skins.sort();
        skins.dedup();
        assert!(skins.len() >= 5);
        assert!(looks.iter().all(|l| !l.apron));
        assert!(looks.iter().all(|l| (0.85..1.1).contains(&l.height)));
    }

    #[test]
    fn staff_wear_aprons() {
        assert!((0..20).all(|s| PersonLook::random(s, true).apron));
    }

    #[test]
    fn presets_resolve() {
        for id in PersonLook::PRESETS {
            let _ = PersonLook::preset(id);
        }
        assert_eq!(PersonLook::preset("guest_333").tone, Tone::Faded);
        assert_eq!(
            PersonLook::preset("guest_mirek"),
            PersonLook::preset("mirek")
        );
        assert!(PersonLook::preset("shiftella_bot").bot);
        let a = PersonLook::preset("anwar");
        assert!(a.tired && a.top_style == TopStyle::Hoodie && !a.apron);
        assert_eq!(a.accessory, Accessory::None, "identity stays subtle");
        let k = PersonLook::preset("guest_kseniia");
        assert_eq!(k, PersonLook::preset("kseniia"));
        assert!(k.accessory == Accessory::Piercings && k.top_style == TopStyle::Blazer);
        assert!(k.hair_style == HairStyle::LongBob && !k.apron && !k.elder);
        assert_eq!(
            PersonLook::preset("someone_new"),
            PersonLook::preset("someone_new")
        );
    }

    #[test]
    fn facing_from_dir() {
        assert_eq!(Facing::from_dir(vec2(1.0, 0.2)), Facing::Right);
        assert_eq!(Facing::from_dir(vec2(-1.0, 0.2)), Facing::Left);
        assert_eq!(Facing::from_dir(vec2(0.0, -1.0)), Facing::Up);
        assert_eq!(Facing::from_dir(vec2(0.1, 1.0)), Facing::Down);
    }

    #[test]
    fn expression_names() {
        assert_eq!(Expression::from_name("Laugh"), Expression::Laugh);
        assert_eq!(Expression::from_name("???"), Expression::Neutral);
    }
}
