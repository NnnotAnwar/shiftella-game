//! Music, ambience and sound effects (owner: integration).
//!
//! Audio never changes the game — it only reacts: sim events, cutscene requests
//! ([`crate::cutscene::AudioRequest`]), UI sounds ([`crate::ui::UiSound`]).
//! Missing files are not fatal: a warning is printed and that sound stays silent.
//!
//! * Music: fifteen looping tracks (menu, calm night, rush, grandma's six jukebox records and
//!   the story's six cues: the two endings, the storm night, the stranger at 3:33, the
//!   franchise and the walk home at dawn) that **crossfade** (2.5 s); the game plays what the
//!   sim's `World::music_track` says ([`Audio::set_music_vol`]), cutscenes ask for their own.
//!   Ducked while dialogue runs.
//! * Ambience: the rain-on-the-window loop ([`Audio::set_rain_level`]: a light rain to a
//!   downpour, [`crate::soundscape::bed`]) and the [`AmbLoop`]s (CC0: the
//!   soup pot, rain on the awning, the storm wind, the cat's purr, wet steps; generated: inside
//!   the train, the evening platform). A loop plays while someone asks for it each frame
//!   ([`Audio::want_amb`]) or a cutscene holds it ([`Audio::hold_amb`]); it fades in and out,
//!   and each one plays once however many ask.
//! * Mini-game loops (design §14): steam (`sfx_coffee_machine` looped) and a soft pour
//!   trickle (a second `amb_rain_window_loop` instance), see [`Audio::set_loops`]; the steam
//!   also runs low while a helper works the espresso machine ([`Audio::want_machine`]).
//! * One-shots: [`Sfx`] by enum or by content id (`content::SFX_IDS`), by priority
//!   ([`crate::soundscape::Prio`]): the player's own / the UI / cutscenes always play
//!   ([`Audio::play_sfx_vol`]); the café's life from the sim ([`Audio::play_event`]) and the
//!   room tone ([`Audio::play_ambient`]) give way on a busy night — a cap on the voices
//!   ringing, on the sounds starting in a moment, and headroom
//!   ([`crate::soundscape::Limiter`]). Every one-shot asked for can be logged
//!   ([`AudioLog`], `SHIFTELLA_AUDIO_LOG=<file>`), muted or not.
//! * A sting (a mini-game's success jingle, [`Sfx::stings`]) dips the music gently while it
//!   plays; dialogue ducks it further.
//! * Volumes come from the settings ([`Audio::set_volumes`]); `M` mutes everything. Below the
//!   mix, quad-snd's soft limiter keeps a pile-up from clipping (vendor patch 15).
//!
//! What plays when over a night (the weather's bed, the room tone, the door, the trains,
//! where a sound is on screen) is decided in [`crate::soundscape`] and
//! `screens::game::sound`.
//!
//! Files: the generated pack (`assets/audio/sfx/`, `music/`) is not in the repository
//! (ElevenLabs licence). The CC0 sounds are (`assets/audio/cc0/`, credits in
//! `assets/audio/CREDITS.md`). A sound id loads from the generated pack first and falls back to
//! `cc0/`, so a generated file can still replace a CC0 one; one-shots may be `.wav` or `.ogg`.
//!
//! Call [`Audio::update`] once per frame (it moves the fades).
//!
//! No output device (a PC without speakers, a CI runner): the patched quad-snd runs silent
//! instead of panicking (vendor/README.md); the boot logs it once and skips loading the
//! sounds ([`check_output_device`]), the settings say so under Sound ([`no_output_device`]).

use macroquad::audio::{
    PlaySoundParams, Sound, load_sound, play_sound, set_sound_volume, stop_sound,
};

use crate::cutscene::AudioRequest;
use crate::soundscape::{Held, Limiter, Prio};
use crate::ui::{ToastKind, UiSound};

/// Base mix (multiplied by the player's volume settings).
const MUSIC_BASE: f32 = 0.55;
const AMBIENCE_BASE: f32 = 0.32;
const SFX_BASE: f32 = 0.85;
/// Seconds for a full crossfade (design §10.3: 2.5 s).
const FADE_SECONDS: f32 = 2.5;
/// Number of music tracks.
pub const TRACKS: usize = 15;
/// Music level while a dialogue line is on screen.
const DUCK: f32 = 0.33;
/// Ambience (rain) under dialogue: a little lower, still clearly audible.
const AMB_DUCK: f32 = 0.75;
/// Seconds to duck down / to come back up (never an abrupt cut).
const DUCK_DOWN_SECONDS: f32 = 0.4;
const DUCK_UP_SECONDS: f32 = 0.8;
/// Music level under a sting (a mini-game's success jingle): a gentle dip, not the dialogue's.
const STING_DUCK: f32 = 0.55;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Track {
    Menu,
    Calm,
    Rush,
    /// Grandma's records (design §10.2).
    PragueSwing,
    PianoTrio,
    BossaRain,
    FolkLullaby,
    Synth2039,
    CafeWaltz,
    /// «Light in the Window»: the regulars gather, the lamp, the platform epilogue, the credits.
    EndingLight,
    /// «The Last Train»: the photo off the wall, the 06:12, the train window, the credits.
    EndingLastTrain,
    /// The storm / a power cut at night: sparse, candlelit (quiet under a blackout).
    StormNight,
    /// The stranger in the grey coat at 3:33.
    Stranger333,
    /// Šindelář and NONSTOP 24 (played softly, [`Track::gain`]).
    Franchise,
    /// The morning summary and the walk home at dawn.
    DawnWalk,
}

impl Track {
    pub const ALL: [Track; TRACKS] = [
        Track::Menu,
        Track::Calm,
        Track::Rush,
        Track::PragueSwing,
        Track::PianoTrio,
        Track::BossaRain,
        Track::FolkLullaby,
        Track::Synth2039,
        Track::CafeWaltz,
        Track::EndingLight,
        Track::EndingLastTrain,
        Track::StormNight,
        Track::Stranger333,
        Track::Franchise,
        Track::DawnWalk,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Track::Menu => "mus_menu_theme",
            Track::Calm => "mus_night_calm_loop",
            Track::Rush => "mus_rush_loop",
            Track::PragueSwing => "jukebox_prague_swing",
            Track::PianoTrio => "jukebox_piano_trio",
            Track::BossaRain => "jukebox_bossa_rain",
            Track::FolkLullaby => "jukebox_folk_lullaby",
            Track::Synth2039 => "jukebox_synth_2039",
            Track::CafeWaltz => "jukebox_cafe_waltz",
            Track::EndingLight => "mus_ending_light",
            Track::EndingLastTrain => "mus_ending_last_train",
            Track::StormNight => "mus_storm_night",
            Track::Stranger333 => "mus_stranger_333",
            Track::Franchise => "mus_franchise_nonstop",
            Track::DawnWalk => "mus_dawn_walk",
        }
    }

    /// Per-track mix (all files are cut to -18 LUFS): the franchise's cold synth sits back.
    fn gain(self) -> f32 {
        match self {
            Track::Franchise => 0.7,
            Track::Stranger333 => 0.9,
            _ => 1.0,
        }
    }

    /// The closing theme the credits keep playing after `ending` (story endings), else the
    /// calm night.
    pub fn for_credits(ending: Option<&str>) -> Track {
        match ending {
            Some("light") => Track::EndingLight,
            Some("last_train") => Track::EndingLastTrain,
            _ => Track::Calm,
        }
    }

    pub fn from_id(id: &str) -> Option<Track> {
        Track::ALL.into_iter().find(|t| t.id() == id)
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// Number of [`Sfx`] sounds.
pub const SFX_COUNT: usize = 52;

/// Short sounds. The number is the index into `Audio::sfx`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sfx {
    DoorBell,
    CashRegister,
    CoffeeMachine,
    CupSaucer,
    Footsteps,
    PowerOutage,
    UiClick,
    EventAlert,
    TrainPass,
    // ── CC0 (assets/audio/cc0/, v0.2 package K) ──
    /// The coffee machine warming up: a short, soft steam hiss.
    MachineHiss,
    /// A steam-wand purge (servicing a worn machine).
    MachinePurge,
    /// The end-of-steaming sputter (a worn appliance asks for attention).
    MachineSputter,
    /// A shot pulled ahead (the tray).
    ShotPull,
    /// Cleaning the group head: a knock, then a blank shot.
    GroupClean,
    /// The portafilter knocked out on the knock box.
    KnockBox,
    /// A pot lid set on / lifted.
    PotLid,
    /// A spoon against the pot (stirring).
    PotStir,
    /// The oven timer's chime.
    OvenDing,
    /// The oven door opening and closing.
    OvenDoor,
    /// The fridge door opening and closing.
    FridgeDoor,
    /// Bottles clinking (the milk comes out).
    BottleClink,
    /// A firework far off over the tracks: a soft thump and the sparks' crackle (Silvestr).
    Firework,
    /// Coins counted out of the till.
    TillCoins,
    /// A trash bag picked up.
    TrashBag,
    /// A wooden door to the outside, open and shut.
    DoorOutside,
    /// A lamp's switch.
    LampSwitch,
    /// Keys locking the café door.
    KeysLock,
    /// Pigeons taking off.
    Pigeons,
    /// A Czech tram's bell.
    TramBell,
    /// A tram passing by.
    TramPass,
    /// The back door's creak.
    DoorCreak,
    /// A phone buzzing twice (a message).
    PhoneBuzz,
    /// A small, soft meow.
    CatMeow,
    /// A book opened.
    BookOpen,
    /// A page turned.
    PageFlip,
    /// A blanket handed over / unfolded.
    Blanket,
    /// One chalk stroke on a board. Not played yet: no UI writes on the menu board (the
    /// specials are set by `Command::SetSpecials`, the signature drink is package I) — play it
    /// (played when the signature drink is chalked on the board).
    Chalk,
    /// A polaroid's shutter (the morning pick; ready for photo mode).
    PhotoShutter,
    /// A polaroid's print coming out (the morning pick; ready for photo mode).
    PhotoEject,
    // ── generated, second batch (2026-12-10; not in the repository) ──
    /// A regional train braking to a stop at the platform (a scene's train stops).
    TrainArrive,
    /// Door-closing beeps, then the train pulls away.
    TrainDepart,
    /// The train's sliding doors open with a hiss and a chime.
    TrainDoors,
    /// The station's PA chime (no voice).
    StationGong,
    /// A small van pulls up, engine off, a door slams (the installers).
    VanArrive,
    /// A cordless screwdriver into a sign bracket.
    Drill,
    /// An aluminium ladder set against a wall.
    Ladder,
    /// An LED shop sign switching on: a click and a buzz (NONSTOP 24).
    NeonOn,
    /// A relay clicks in under the sill and a faint hum: the window lamp's battery.
    BatteryClick,
    /// Milk / coffee poured from a small jug (the mini-games).
    Pour,
    /// Hot water poured from the kettle (the mini-games).
    TeaPour,
    /// A cozy three-note jingle: a mini-game's cup is done.
    MgSuccess,
    /// One soft sparkle: a star lit on a mini-game's live star bar.
    Star,
}

impl Sfx {
    pub const ALL: [Sfx; SFX_COUNT] = [
        Sfx::DoorBell,
        Sfx::CashRegister,
        Sfx::CoffeeMachine,
        Sfx::CupSaucer,
        Sfx::Footsteps,
        Sfx::PowerOutage,
        Sfx::UiClick,
        Sfx::EventAlert,
        Sfx::TrainPass,
        Sfx::MachineHiss,
        Sfx::MachinePurge,
        Sfx::MachineSputter,
        Sfx::ShotPull,
        Sfx::GroupClean,
        Sfx::KnockBox,
        Sfx::PotLid,
        Sfx::PotStir,
        Sfx::OvenDing,
        Sfx::OvenDoor,
        Sfx::FridgeDoor,
        Sfx::BottleClink,
        Sfx::Firework,
        Sfx::TillCoins,
        Sfx::TrashBag,
        Sfx::DoorOutside,
        Sfx::LampSwitch,
        Sfx::KeysLock,
        Sfx::Pigeons,
        Sfx::TramBell,
        Sfx::TramPass,
        Sfx::DoorCreak,
        Sfx::PhoneBuzz,
        Sfx::CatMeow,
        Sfx::BookOpen,
        Sfx::PageFlip,
        Sfx::Blanket,
        Sfx::Chalk,
        Sfx::PhotoShutter,
        Sfx::PhotoEject,
        Sfx::TrainArrive,
        Sfx::TrainDepart,
        Sfx::TrainDoors,
        Sfx::StationGong,
        Sfx::VanArrive,
        Sfx::Drill,
        Sfx::Ladder,
        Sfx::NeonOn,
        Sfx::BatteryClick,
        Sfx::Pour,
        Sfx::TeaPour,
        Sfx::MgSuccess,
        Sfx::Star,
    ];

    /// Content id (`content::SFX_IDS`).
    pub fn id(self) -> &'static str {
        match self {
            Sfx::DoorBell => "sfx_door_bell",
            Sfx::CashRegister => "sfx_cash_register",
            Sfx::CoffeeMachine => "sfx_coffee_machine",
            Sfx::CupSaucer => "sfx_cup_saucer",
            Sfx::Footsteps => "sfx_footsteps_tile",
            Sfx::PowerOutage => "sfx_power_outage",
            Sfx::UiClick => "ui_click",
            Sfx::EventAlert => "ui_alert_event",
            Sfx::TrainPass => "amb_train_pass_far",
            Sfx::MachineHiss => "sfx_machine_hiss",
            Sfx::MachinePurge => "sfx_machine_purge",
            Sfx::MachineSputter => "sfx_machine_sputter",
            Sfx::ShotPull => "sfx_shot_pull",
            Sfx::GroupClean => "sfx_group_clean",
            Sfx::KnockBox => "sfx_knock_box",
            Sfx::PotLid => "sfx_pot_lid",
            Sfx::PotStir => "sfx_pot_stir",
            Sfx::OvenDing => "sfx_oven_ding",
            Sfx::OvenDoor => "sfx_oven_door",
            Sfx::FridgeDoor => "sfx_fridge_door",
            Sfx::BottleClink => "sfx_bottle_clink",
            Sfx::Firework => "sfx_firework_far",
            Sfx::TillCoins => "sfx_till_coins",
            Sfx::TrashBag => "sfx_trash_bag",
            Sfx::DoorOutside => "sfx_door_outside",
            Sfx::LampSwitch => "sfx_lamp_switch",
            Sfx::KeysLock => "sfx_keys_lock",
            Sfx::Pigeons => "sfx_pigeons",
            Sfx::TramBell => "sfx_tram_bell",
            Sfx::TramPass => "sfx_tram_pass",
            Sfx::DoorCreak => "sfx_door_creak",
            Sfx::PhoneBuzz => "sfx_phone_buzz",
            Sfx::CatMeow => "sfx_cat_meow",
            Sfx::BookOpen => "sfx_book_open",
            Sfx::PageFlip => "sfx_page_flip",
            Sfx::Blanket => "sfx_blanket",
            Sfx::Chalk => "sfx_chalk",
            Sfx::PhotoShutter => "photo_shutter",
            Sfx::PhotoEject => "photo_eject",
            Sfx::TrainArrive => "sfx_train_arrive",
            Sfx::TrainDepart => "sfx_train_depart",
            Sfx::TrainDoors => "sfx_train_doors",
            Sfx::StationGong => "sfx_station_gong",
            Sfx::VanArrive => "sfx_van_arrive",
            Sfx::Drill => "sfx_drill",
            Sfx::Ladder => "sfx_ladder",
            Sfx::NeonOn => "sfx_neon_on",
            Sfx::BatteryClick => "sfx_battery_click",
            Sfx::Pour => "sfx_pour",
            Sfx::TeaPour => "sfx_tea_pour",
            Sfx::MgSuccess => "sfx_mg_success",
            Sfx::Star => "ui_star",
        }
    }

    /// A CC0 sound shipped in the repository (`assets/audio/cc0/`), not the generated pack.
    /// Every sound is listed (no catch-all): a new one has to say where it comes from.
    pub fn is_cc0(self) -> bool {
        match self {
            Sfx::DoorBell
            | Sfx::CashRegister
            | Sfx::CoffeeMachine
            | Sfx::CupSaucer
            | Sfx::Footsteps
            | Sfx::PowerOutage
            | Sfx::UiClick
            | Sfx::EventAlert
            | Sfx::TrainPass
            | Sfx::TrainArrive
            | Sfx::TrainDepart
            | Sfx::TrainDoors
            | Sfx::StationGong
            | Sfx::VanArrive
            | Sfx::Drill
            | Sfx::Ladder
            | Sfx::NeonOn
            | Sfx::BatteryClick
            | Sfx::Pour
            | Sfx::TeaPour
            | Sfx::MgSuccess
            | Sfx::Star => false,
            Sfx::MachineHiss
            | Sfx::MachinePurge
            | Sfx::MachineSputter
            | Sfx::ShotPull
            | Sfx::GroupClean
            | Sfx::KnockBox
            | Sfx::PotLid
            | Sfx::PotStir
            | Sfx::OvenDing
            | Sfx::OvenDoor
            | Sfx::FridgeDoor
            | Sfx::BottleClink
            | Sfx::Firework
            | Sfx::TillCoins
            | Sfx::TrashBag
            | Sfx::DoorOutside
            | Sfx::LampSwitch
            | Sfx::KeysLock
            | Sfx::Pigeons
            | Sfx::TramBell
            | Sfx::TramPass
            | Sfx::DoorCreak
            | Sfx::PhoneBuzz
            | Sfx::CatMeow
            | Sfx::BookOpen
            | Sfx::PageFlip
            | Sfx::Blanket
            | Sfx::Chalk
            | Sfx::PhotoShutter
            | Sfx::PhotoEject => true,
        }
    }

    pub fn from_id(id: &str) -> Option<Sfx> {
        Sfx::ALL.into_iter().find(|s| s.id() == id)
    }

    fn paths(self) -> Vec<String> {
        sound_paths(self.id())
    }

    /// Per-sound mix so the loud ones sit nicely under the music.
    fn gain(self) -> f32 {
        match self {
            Sfx::UiClick => 0.35,
            Sfx::Footsteps => 0.35,
            Sfx::CoffeeMachine => 0.45,
            // the cup and the bell are cut hotter than the rest of the first batch (-17 and
            // -14 LUFS against -22…-25): brought down to sit with the other café sounds
            // (soundscape loudness check, 2026-12-17)
            Sfx::CupSaucer => 0.4,
            Sfx::CashRegister => 0.5,
            Sfx::DoorBell => 0.35,
            Sfx::TrainPass => 0.8,
            Sfx::EventAlert => 0.6,
            Sfx::PowerOutage => 0.9,
            // the CC0 files are all cut to the same loudness (-24 LUFS, like the coffee machine)
            Sfx::MachineHiss | Sfx::MachinePurge | Sfx::ShotPull => 0.5,
            Sfx::MachineSputter => 0.45,
            Sfx::GroupClean | Sfx::KnockBox => 0.5,
            Sfx::PotLid | Sfx::PotStir => 0.45,
            Sfx::OvenDing => 0.55,
            Sfx::OvenDoor | Sfx::FridgeDoor | Sfx::DoorOutside => 0.5,
            Sfx::BottleClink => 0.4,
            Sfx::Firework => 0.5,
            Sfx::TillCoins => 0.55,
            Sfx::TrashBag => 0.45,
            Sfx::LampSwitch => 0.4,
            Sfx::KeysLock => 0.55,
            Sfx::Pigeons => 0.5,
            Sfx::TramBell => 0.55,
            Sfx::TramPass => 0.7,
            Sfx::DoorCreak => 0.5,
            Sfx::PhoneBuzz => 0.5,
            Sfx::CatMeow => 0.5,
            Sfx::BookOpen | Sfx::PageFlip => 0.45,
            Sfx::Blanket => 0.45,
            Sfx::Chalk => 0.4,
            Sfx::PhotoShutter | Sfx::PhotoEject => 0.55,
            // the second batch is cut louder (-16…-20 LUFS): the trains, the van and the tools
            // sit well under the music, the pours and the star are small UI-level sounds
            Sfx::TrainArrive | Sfx::TrainDepart | Sfx::VanArrive => 0.33,
            Sfx::TrainDoors | Sfx::StationGong => 0.36,
            Sfx::Drill | Sfx::Ladder => 0.34,
            Sfx::NeonOn | Sfx::BatteryClick => 0.47,
            Sfx::Pour => 0.38,
            Sfx::TeaPour => 0.43,
            Sfx::MgSuccess => 0.45,
            Sfx::Star => 0.3,
        }
    }

    /// Length in seconds (measured from the files, 2026-12-17): how long a one-shot rings,
    /// for the voice cap ([`crate::soundscape::Limiter`]) and how long a sting ducks the music.
    pub fn secs(self) -> f32 {
        match self {
            Sfx::DoorBell | Sfx::CashRegister | Sfx::EventAlert | Sfx::PhotoEject => 1.48,
            Sfx::CoffeeMachine => 6.0,
            Sfx::CupSaucer | Sfx::CatMeow => 1.0,
            Sfx::Footsteps | Sfx::PowerOutage | Sfx::StationGong | Sfx::TrainDoors => 3.0,
            Sfx::Drill | Sfx::NeonOn => 3.0,
            Sfx::UiClick => 0.48,
            Sfx::TrainPass => 12.0,
            Sfx::MachineHiss => 1.4,
            Sfx::MachinePurge => 1.9,
            Sfx::MachineSputter => 1.3,
            Sfx::ShotPull => 1.8,
            Sfx::GroupClean => 1.53,
            Sfx::KnockBox => 0.19,
            Sfx::PotLid => 1.2,
            Sfx::PotStir => 0.9,
            Sfx::OvenDing => 2.1,
            Sfx::OvenDoor => 1.37,
            Sfx::FridgeDoor => 1.77,
            Sfx::BottleClink => 0.6,
            Sfx::Firework => 1.9,
            Sfx::TillCoins => 0.85,
            Sfx::TrashBag => 1.5,
            Sfx::DoorOutside => 1.31,
            Sfx::LampSwitch | Sfx::BookOpen => 0.15,
            Sfx::KeysLock => 2.2,
            Sfx::Pigeons => 2.3,
            Sfx::TramBell => 1.6,
            Sfx::TramPass => 7.0,
            Sfx::DoorCreak | Sfx::Blanket => 0.66,
            Sfx::PhoneBuzz => 1.7,
            Sfx::PageFlip => 0.77,
            Sfx::Chalk => 0.48,
            Sfx::PhotoShutter => 0.7,
            Sfx::TrainArrive | Sfx::TrainDepart => 10.0,
            Sfx::VanArrive => 6.0,
            Sfx::Ladder | Sfx::BatteryClick | Sfx::MgSuccess => 2.0,
            Sfx::Pour => 0.75,
            Sfx::TeaPour => 1.75,
            Sfx::Star => 1.2,
        }
    }

    /// The gap before the same café sound (sim events, the room tone) may ring again: a
    /// train's passengers coming in are a few rings of the bell, not a carillon.
    pub fn event_cooldown(self) -> f32 {
        match self {
            Sfx::UiClick => 0.04,
            Sfx::DoorBell => 1.2,
            Sfx::CashRegister | Sfx::EventAlert | Sfx::BottleClink => 0.8,
            Sfx::CupSaucer | Sfx::KnockBox => 1.5,
            Sfx::CoffeeMachine => 3.0,
            Sfx::Footsteps => 2.5,
            Sfx::TrainPass => 6.0,
            Sfx::StationGong => 4.0,
            Sfx::OvenDing => 2.0,
            Sfx::TeaPour | Sfx::PotLid | Sfx::FridgeDoor | Sfx::PageFlip => 1.0,
            _ => 0.35,
        }
    }

    /// A sting the music dips under while it plays (a mini-game's cup is done).
    pub fn stings(self) -> bool {
        matches!(self, Sfx::MgSuccess)
    }
}

/// Where a sound id may live: the generated pack first, then the CC0 folder; one-shots prefer
/// `.wav`, `amb_` loops `.ogg`, and either extension is accepted.
pub fn sound_paths(id: &str) -> Vec<String> {
    let exts = if id.starts_with("amb_") {
        ["ogg", "wav"]
    } else {
        ["wav", "ogg"]
    };
    let mut v = Vec::with_capacity(4);
    for dir in ["assets/audio/sfx", CC0_DIR] {
        for ext in exts {
            v.push(format!("{dir}/{id}.{ext}"));
        }
    }
    v
}

/// The CC0 sounds committed with the source (credits in `assets/audio/CREDITS.md`).
pub const CC0_DIR: &str = "assets/audio/cc0";

/// Number of [`AmbLoop`]s.
pub const AMB_COUNT: usize = 7;

/// The ambience loops: CC0 (`assets/audio/cc0/<id>.ogg`) and generated (`assets/audio/sfx/`,
/// not in the repository). Each plays at most once, at the loudest level asked for this
/// frame ([`Audio::want_amb`]) or held by a cutscene ([`Audio::hold_amb`]), and fades in and
/// out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmbLoop {
    /// A pot of soup simmering on the stove.
    Soup,
    /// Light rain on the awning over the back step.
    RainAwning,
    /// Wind howling through a window crack (the storm night).
    Storm,
    /// The station cat purring close by.
    CatPurr,
    /// Steps on the wet pavement (the walk home).
    WetSteps,
    /// Inside a moving train at night, the wheels' clack (generated; «The Last Train»).
    TrainInterior,
    /// A quiet platform in the evening, light drizzle (generated; «Light in the Window»).
    PlatformEvening,
}

impl AmbLoop {
    pub const ALL: [AmbLoop; AMB_COUNT] = [
        AmbLoop::Soup,
        AmbLoop::RainAwning,
        AmbLoop::Storm,
        AmbLoop::CatPurr,
        AmbLoop::WetSteps,
        AmbLoop::TrainInterior,
        AmbLoop::PlatformEvening,
    ];

    pub fn id(self) -> &'static str {
        match self {
            AmbLoop::Soup => "amb_soup_simmer",
            AmbLoop::RainAwning => "amb_rain_awning",
            AmbLoop::Storm => "amb_storm",
            AmbLoop::CatPurr => "amb_cat_purr",
            AmbLoop::WetSteps => "amb_wet_steps",
            AmbLoop::TrainInterior => "amb_train_interior",
            AmbLoop::PlatformEvening => "amb_platform_evening",
        }
    }

    /// Shipped in the repository (`assets/audio/cc0/`), not the generated pack.
    pub fn is_cc0(self) -> bool {
        match self {
            AmbLoop::Soup
            | AmbLoop::RainAwning
            | AmbLoop::Storm
            | AmbLoop::CatPurr
            | AmbLoop::WetSteps => true,
            AmbLoop::TrainInterior | AmbLoop::PlatformEvening => false,
        }
    }

    pub fn from_id(id: &str) -> Option<AmbLoop> {
        AmbLoop::ALL.into_iter().find(|a| a.id() == id)
    }

    /// Mix level (the files are all -24 LUFS, like the rain on the window).
    fn gain(self) -> f32 {
        match self {
            AmbLoop::Soup => 0.7,
            AmbLoop::RainAwning => 1.5,
            AmbLoop::Storm => 1.3,
            AmbLoop::CatPurr => 1.6,
            AmbLoop::WetSteps => 1.2,
            AmbLoop::TrainInterior => 1.1,
            AmbLoop::PlatformEvening => 1.2,
        }
    }
}

/// The mixer state that does not need a sound device (testable).
#[derive(Debug, Clone)]
pub struct Mix {
    /// Current level 0..1 per track.
    pub level: [f32; TRACKS],
    /// Wanted track (`None` = silence).
    pub target: Option<Track>,
    /// Volume of each track while it plays (the quiet-hour piano runs at 0.7)…
    pub track_volume: [f32; TRACKS],
    /// …and the volume it is at now: a playing track glides to a new one (the storm music
    /// a scene played at full goes quiet under the blackout after it), a silent one jumps.
    pub track_vol_now: [f32; TRACKS],
    /// Mini-game loops: wanted and current level (steam, trickle).
    pub loop_target: [f32; 2],
    pub loop_level: [f32; 2],
    /// Music multiplier while dialogue / narration text is on screen (1 = none).
    pub duck: f32,
    /// Ambience multiplier while text is on screen.
    pub amb_duck: f32,
    pub music_volume: f32,
    pub sfx_volume: f32,
    pub muted: bool,
    /// Rain on the window: wanted level (0..1, [`crate::soundscape::bed`]) and the current one.
    pub rain: f32,
    pub rain_level: f32,
    /// Seconds a sting still ducks the music ([`Sfx::stings`]).
    pub sting: f32,
    /// The espresso machine working (a helper making a coffee): the steam loop at this level
    /// under the mini-game's own (asked every frame, cleared by [`Audio::update`]).
    pub machine_want: f32,
    /// Ambience loops: asked for this frame (cleared by [`Audio::update`]), held by a cutscene,
    /// and the current (fading) level.
    pub amb_want: [f32; AMB_COUNT],
    pub amb_hold: [f32; AMB_COUNT],
    pub amb_level: [f32; AMB_COUNT],
}

impl Default for Mix {
    fn default() -> Self {
        Mix {
            level: [0.0; TRACKS],
            target: None,
            track_volume: [1.0; TRACKS],
            track_vol_now: [1.0; TRACKS],
            loop_target: [0.0; 2],
            loop_level: [0.0; 2],
            duck: 1.0,
            amb_duck: 1.0,
            music_volume: 0.7,
            sfx_volume: 0.8,
            muted: false,
            rain: 0.0,
            rain_level: 0.0,
            sting: 0.0,
            machine_want: 0.0,
            amb_want: [0.0; AMB_COUNT],
            amb_hold: [0.0; AMB_COUNT],
            amb_level: [0.0; AMB_COUNT],
        }
    }
}

impl Mix {
    /// Moves the fades by `dt` seconds.
    pub fn step(&mut self, dt: f32, ducked: bool) {
        let k = dt / FADE_SECONDS;
        for t in Track::ALL {
            let (v, to) = (self.track_vol_now[t.index()], self.track_volume[t.index()]);
            self.track_vol_now[t.index()] = if self.level[t.index()] <= 0.0 {
                to
            } else if v < to {
                (v + k).min(to)
            } else {
                (v - k).max(to)
            };
            let want = if self.target == Some(t) { 1.0 } else { 0.0 };
            let l = &mut self.level[t.index()];
            *l = if *l < want {
                (*l + k).min(want)
            } else {
                (*l - k * 1.3).max(want)
            };
        }
        // linear ramps towards the target: down at the pace that takes the dialogue duck
        // DUCK_DOWN_SECONDS, back up in DUCK_UP_SECONDS (a sting dips at the same pace)
        let ramp = |v: f32, to: f32, low: f32| {
            if v > to {
                (v - dt * (1.0 - low) / DUCK_DOWN_SECONDS).max(to)
            } else {
                (v + dt * (1.0 - low) / DUCK_UP_SECONDS).min(to)
            }
        };
        self.sting = (self.sting - dt).max(0.0);
        let music_to = if ducked {
            DUCK
        } else if self.sting > 0.0 {
            STING_DUCK
        } else {
            1.0
        };
        self.duck = ramp(self.duck, music_to, DUCK);
        self.amb_duck = ramp(self.amb_duck, if ducked { AMB_DUCK } else { 1.0 }, AMB_DUCK);
        // mini-game loops follow quickly (a held steam wand, a pour); the machine working
        // under it keeps the steam at its own low level
        for i in 0..2 {
            let want = if i == 0 {
                self.loop_target[0].max(self.machine_want)
            } else {
                self.loop_target[i]
            };
            let l = self.loop_level[i];
            let k = dt / 0.18;
            self.loop_level[i] = if l < want {
                (l + k).min(want)
            } else {
                (l - k).max(want)
            };
        }
        let rain_target = self.rain.clamp(0.0, 1.0);
        self.rain_level = if self.rain_level < rain_target {
            (self.rain_level + dt / 1.5).min(rain_target)
        } else {
            // down to the target, not past it (raining, it used to dip every other frame)
            (self.rain_level - dt / 2.0).max(rain_target)
        };
        // ambience loops: in over 1.2 s, out over 1.6 s (never an abrupt cut)
        for i in 0..AMB_COUNT {
            let want = self.amb_want[i].max(self.amb_hold[i]).clamp(0.0, 1.0);
            let l = self.amb_level[i];
            self.amb_level[i] = if l < want {
                (l + dt / 1.2).min(want)
            } else {
                (l - dt / 1.6).max(want)
            };
        }
    }

    #[cfg(test)]
    fn amb_gain_full(&self, a: AmbLoop) -> f32 {
        AMBIENCE_BASE * self.sfx_volume * self.amb_duck * a.gain()
    }

    /// Volume of an ambience loop.
    pub fn amb_gain(&self, a: AmbLoop) -> f32 {
        if self.muted {
            return 0.0;
        }
        AMBIENCE_BASE * self.sfx_volume * self.amb_duck * a.gain() * self.amb_level[a as usize]
    }

    /// Final playback volume of a music track.
    pub fn music_gain(&self, t: Track) -> f32 {
        if self.muted {
            return 0.0;
        }
        MUSIC_BASE
            * self.music_volume
            * self.duck
            * self.level[t.index()]
            * self.track_vol_now[t.index()]
            * t.gain()
    }

    /// Volume of a mini-game loop (0 = steam, 1 = trickle).
    pub fn loop_gain(&self, i: usize) -> f32 {
        if self.muted {
            return 0.0;
        }
        SFX_BASE * self.sfx_volume * self.loop_level[i] * if i == 0 { 0.5 } else { 0.9 }
    }

    pub fn rain_gain(&self) -> f32 {
        if self.muted {
            return 0.0;
        }
        AMBIENCE_BASE
            * self.sfx_volume.max(self.music_volume * 0.6)
            * self.rain_level
            * self.amb_duck
    }

    pub fn sfx_gain(&self, s: Sfx, volume: f32) -> f32 {
        if self.muted {
            return 0.0;
        }
        SFX_BASE * self.sfx_volume * s.gain() * volume
    }
}

pub struct Audio {
    music: [Option<Sound>; TRACKS],
    /// A looping track is currently started (so `update` can stop silent ones).
    playing: [bool; TRACKS],
    /// Mini-game loops: steam (the coffee machine) and a pour trickle (rain, second instance).
    loops: [Option<Sound>; 2],
    loop_playing: [bool; 2],
    rain: Option<Sound>,
    rain_playing: bool,
    sfx: Vec<Option<Sound>>,
    amb: [Option<Sound>; AMB_COUNT],
    amb_playing: [bool; AMB_COUNT],
    pub mix: Mix,
    /// Small cooldowns so a busy café does not machine-gun the same sound.
    cooldown: [f32; SFX_COUNT],
    /// The volume each one-shot last started at (0 = never), and the sound volume / mute the
    /// ones still ringing were last mixed at ([`retuned_sfx`]).
    sfx_vol: [f32; SFX_COUNT],
    sfx_applied: (f32, bool),
    /// The voice cap and the busy-night density ([`crate::soundscape::Limiter`]).
    limiter: Limiter,
    /// Seconds since start (for the log).
    t: f32,
    /// The game clock (minutes since 22:00) the log stamps, if a night is on.
    clock: Option<i32>,
    /// Every one-shot asked for, played or held (`SHIFTELLA_AUDIO_LOG`, tests).
    log: Option<AudioLog>,
}

/// One one-shot asked for ([`AudioLog`]).
#[derive(Debug, Clone, PartialEq)]
pub struct LogEntry {
    /// Seconds since the mixer started.
    pub t: f32,
    /// Game minutes since 22:00, if a night is on.
    pub clock: Option<i32>,
    pub sfx: Sfx,
    pub prio: Prio,
    /// The volume it started at (before the player's sliders / mute), 0 if held.
    pub volume: f32,
    /// Why it did not play.
    pub held: Option<Held>,
}

/// The audio log: every one-shot the game asks for, with what became of it. Kept in memory
/// (tests: [`Audio::start_log`]) and, with `SHIFTELLA_AUDIO_LOG=<file>`, written as
/// tab-separated lines (`t clock id prio volume held`) — it works muted and in hidden runs,
/// to see how busy a night sounds without listening.
#[derive(Debug, Default)]
pub struct AudioLog {
    pub entries: Vec<LogEntry>,
    file: Option<std::io::BufWriter<std::fs::File>>,
}

impl AudioLog {
    fn push(&mut self, e: LogEntry) {
        if let Some(f) = &mut self.file {
            use std::io::Write;
            let clock = e.clock.map(|c| c.to_string()).unwrap_or_else(|| "-".into());
            let held = e.held.map(Held::id).unwrap_or("played");
            let _ = writeln!(
                f,
                "{:.2}\t{clock}\t{}\t{}\t{:.3}\t{held}",
                e.t,
                e.sfx.id(),
                e.prio.id(),
                e.volume
            );
            let _ = f.flush();
            return;
        }
        self.entries.push(e);
    }
}

/// `SHIFTELLA_AUDIO_LOG=<file>`: the log goes to that file (created anew).
fn log_from_env() -> Option<AudioLog> {
    let path = std::env::var("SHIFTELLA_AUDIO_LOG").ok()?;
    match std::fs::File::create(&path) {
        Ok(f) => {
            let mut w = std::io::BufWriter::new(f);
            use std::io::Write;
            let _ = writeln!(w, "t\tclock\tid\tprio\tvolume\tresult");
            Some(AudioLog {
                entries: Vec::new(),
                file: Some(w),
            })
        }
        Err(e) => {
            eprintln!("warning: can't write the audio log {path}: {e}");
            None
        }
    }
}

/// The first of `paths` that exists (see [`sound_paths`]).
async fn load_first(paths: &[String]) -> Option<Sound> {
    let path = paths
        .iter()
        .find(|p| std::path::Path::new(p.as_str()).exists())?;
    load(path).await
}

async fn load(path: &str) -> Option<Sound> {
    // release builds ship the audio; a source checkout may not have it — stay silent
    if !std::path::Path::new(path).exists() {
        return None;
    }
    match load_sound(path).await {
        Ok(sound) => Some(sound),
        Err(e) => {
            eprintln!("warning: can't load sound {path}: {e}");
            None
        }
    }
}

/// Some audio is present: the generated pack (not in the source repository) or the CC0
/// sounds (committed).
pub fn audio_available() -> bool {
    ["assets/audio/music", "assets/audio/sfx", CC0_DIR]
        .iter()
        .any(|d| std::path::Path::new(d).is_dir())
}

/// Why sound can't be heard, if the audio backend found no output device (the game then
/// runs silent). `None` while it works — or while it is still opening the device.
pub fn no_output_device() -> Option<String> {
    match quad_snd::output_status() {
        quad_snd::OutputStatus::Unavailable(why) => Some(why),
        _ => None,
    }
}

/// At boot: is there no output device? Waits a moment if the backend is still opening it
/// (its own thread on Windows; long done by then in practice) and, if there is none, says so
/// once in the log — `warn  audio: no output device, running without sound (<why>)`.
/// `true`: the game runs silent (no point decoding the sounds).
pub fn check_output_device() -> bool {
    match quad_snd::wait_output_status(std::time::Duration::from_secs(2)) {
        quad_snd::OutputStatus::Unavailable(why) => {
            eprintln!("warning: no audio output device ({why}) — playing without sound");
            crate::crashlog::warn(&format!(
                "audio: no output device, running without sound ({why})"
            ));
            true
        }
        _ => false,
    }
}

/// The generated pack (music, the original SFX) is present — release builds only.
pub fn generated_pack_available() -> bool {
    std::path::Path::new("assets/audio/music").is_dir()
}

impl Audio {
    /// Silent mixer (headless tests, `SHIFTELLA_SHOT` runs).
    pub fn silent() -> Audio {
        Audio {
            music: Default::default(),
            playing: [false; TRACKS],
            loops: [None, None],
            loop_playing: [false; 2],
            rain: None,
            rain_playing: false,
            sfx: Sfx::ALL.iter().map(|_| None).collect(),
            amb: Default::default(),
            amb_playing: [false; AMB_COUNT],
            mix: Mix::default(),
            cooldown: [0.0; SFX_COUNT],
            sfx_vol: [0.0; SFX_COUNT],
            sfx_applied: (Mix::default().sfx_volume, false),
            limiter: Limiter::default(),
            t: 0.0,
            clock: None,
            log: log_from_env(),
        }
    }

    /// Keeps the one-shots asked for from now on in memory ([`Audio::log`]).
    pub fn start_log(&mut self) {
        self.log = Some(AudioLog::default());
    }

    /// The log, if one is kept.
    pub fn log(&self) -> Option<&AudioLog> {
        self.log.as_ref()
    }

    /// The game clock for the log (minutes since 22:00; `None` off the night).
    pub fn set_clock(&mut self, minutes_since_open: Option<i32>) {
        self.clock = minutes_since_open;
    }

    /// One-shots ringing now (by their lengths; muted ones count too).
    pub fn voices(&self) -> usize {
        self.limiter.voices()
    }

    /// Number of files [`Audio::load_step`] goes through.
    pub const FILES: usize = TRACKS + 3 + SFX_COUNT + AMB_COUNT;

    /// Loads file number `i` (0..[`Audio::FILES`]) — lets the boot screen draw between files.
    pub async fn load_step(&mut self, i: usize) {
        if i < TRACKS {
            let t = Track::ALL[i];
            self.music[i] = load(&format!("assets/audio/music/{}.ogg", t.id())).await;
        } else if i == TRACKS {
            self.rain = load("assets/audio/sfx/amb_rain_window_loop.ogg").await;
        } else if i == TRACKS + 1 {
            self.loops[0] = load_first(&Sfx::CoffeeMachine.paths()).await;
        } else if i == TRACKS + 2 {
            self.loops[1] = load("assets/audio/sfx/amb_rain_window_loop.ogg").await;
        } else if let Some(s) = Sfx::ALL.get(i - TRACKS - 3) {
            self.sfx[i - TRACKS - 3] = load_first(&s.paths()).await;
        } else if let Some(a) = AmbLoop::ALL.get(i - TRACKS - 3 - SFX_COUNT) {
            self.amb[*a as usize] = load_first(&sound_paths(a.id())).await;
        }
    }

    pub fn set_volumes(&mut self, music: f32, sfx: f32) {
        self.mix.music_volume = music.clamp(0.0, 1.0);
        self.mix.sfx_volume = sfx.clamp(0.0, 1.0);
    }

    /// Crossfade to `track` (`None` = fade out).
    pub fn set_music(&mut self, track: Option<Track>) {
        self.set_music_vol(track, 1.0);
    }

    /// Crossfade to `track`, played at `volume` (0..1) of the music level.
    pub fn set_music_vol(&mut self, track: Option<Track>, volume: f32) {
        self.mix.target = track;
        if let Some(t) = track {
            self.mix.track_volume[t.index()] = volume.clamp(0.0, 1.0);
        }
    }

    /// Mini-game loops this frame (0..1 each): steam hiss and pour trickle (§14).
    pub fn set_loops(&mut self, steam: f32, trickle: f32) {
        self.mix.loop_target = [steam.clamp(0.0, 1.0), trickle.clamp(0.0, 1.0)];
    }

    pub fn music(&self) -> Option<Track> {
        self.mix.target
    }

    pub fn set_rain(&mut self, on: bool) {
        self.set_rain_level(if on { 1.0 } else { 0.0 });
    }

    /// Rain on the window at `level` (0..1): a light rain to a downpour
    /// ([`crate::soundscape::bed`]).
    pub fn set_rain_level(&mut self, level: f32) {
        self.mix.rain = level.clamp(0.0, 1.0);
    }

    /// The espresso machine is working this frame (a helper making a coffee), at `level`
    /// (0..1, already placed: [`crate::soundscape::spatial_gain`]). Call every frame it runs.
    pub fn want_machine(&mut self, level: f32) {
        self.mix.machine_want = self.mix.machine_want.max(level.clamp(0.0, 1.0));
    }

    /// Asks for an ambience loop this frame at `level` (0..1); call every frame it should play. The
    /// loudest ask wins, so several pots on the stove are still one soup loop.
    pub fn want_amb(&mut self, a: AmbLoop, level: f32) {
        let w = &mut self.mix.amb_want[a as usize];
        *w = w.max(level.clamp(0.0, 1.0));
    }

    /// Holds an ambience loop at `level` until it is set again (`0` = let it fade out) — cutscenes.
    pub fn hold_amb(&mut self, a: AmbLoop, level: f32) {
        self.mix.amb_hold[a as usize] = level.clamp(0.0, 1.0);
    }

    pub fn toggle_mute(&mut self) -> bool {
        self.mix.muted = !self.mix.muted;
        self.mix.muted
    }

    pub fn play_sfx(&mut self, sfx: Sfx) {
        self.play_sfx_vol(sfx, 1.0);
    }

    /// A foreground one-shot (the player's own action, the UI, a cutscene, a mini-game): it
    /// always plays (only the same sound a moment ago holds it back).
    pub fn play_sfx_vol(&mut self, sfx: Sfx, volume: f32) {
        self.play(sfx, volume, Prio::Foreground);
    }

    /// A café sound from the sim (the door, the till, cups, trains): it waits out a longer
    /// gap per sound ([`Sfx::event_cooldown`]) and gives way on a busy night
    /// ([`crate::soundscape::Limiter`]).
    pub fn play_event(&mut self, sfx: Sfx, volume: f32) {
        self.play(sfx, volume, Prio::Event);
    }

    /// One of the room's small sounds ([`crate::soundscape::RoomTone`]): the first to go.
    pub fn play_ambient(&mut self, sfx: Sfx, volume: f32) {
        self.play(sfx, volume, Prio::Ambient);
    }

    pub fn play(&mut self, sfx: Sfx, volume: f32, prio: Prio) {
        let i = sfx as usize;
        let mut entry = LogEntry {
            t: self.t,
            clock: self.clock,
            sfx,
            prio,
            volume: 0.0,
            held: None,
        };
        if self.cooldown[i] > 0.0 {
            entry.held = Some(Held::Cooldown);
            self.log_entry(entry);
            return;
        }
        let k = match self.limiter.admit(sfx.secs(), prio) {
            Ok(k) => k,
            Err(h) => {
                entry.held = Some(h);
                self.log_entry(entry);
                return;
            }
        };
        let volume = volume * k;
        self.cooldown[i] = match (prio, sfx) {
            (Prio::Foreground, Sfx::UiClick) => 0.04,
            (Prio::Foreground, Sfx::Footsteps) => 2.5,
            (Prio::Foreground, _) => 0.35,
            _ => sfx.event_cooldown(),
        };
        entry.volume = volume;
        self.log_entry(entry);
        if sfx.stings() {
            self.mix.sting = self.mix.sting.max(sfx.secs());
        }
        let v = self.mix.sfx_gain(sfx, volume);
        if v <= 0.001 {
            return;
        }
        if let Some(s) = &self.sfx[i] {
            play_sound(
                s,
                PlaySoundParams {
                    looped: false,
                    volume: v,
                },
            );
            self.sfx_vol[i] = volume;
        }
    }

    fn log_entry(&mut self, e: LogEntry) {
        if let Some(l) = &mut self.log {
            l.push(e);
        }
    }

    /// A cutscene's sound request.
    pub fn request(&mut self, r: &AudioRequest) {
        match r {
            AudioRequest::Music { track } => {
                let t = track.as_deref().and_then(Track::from_id);
                // the track already on keeps its level (the storm music quiet in a blackout
                // doesn't jump up when the storm's scene asks for it)
                if t.is_none() || t != self.mix.target {
                    self.set_music(t);
                }
            }
            AudioRequest::Sfx { id, volume } => {
                if id == "amb_rain_window_loop" {
                    self.set_rain(*volume > 0.0);
                } else if let Some(a) = AmbLoop::from_id(id) {
                    self.hold_amb(a, *volume);
                } else if let Some(s) = Sfx::from_id(id) {
                    self.play_sfx_vol(s, *volume);
                }
            }
            // the scene is over: its loops fade out (the café asks for its own every frame)
            AudioRequest::ReleaseLoops => self.mix.amb_hold = [0.0; AMB_COUNT],
        }
    }

    pub fn ui_sound(&mut self, s: UiSound) {
        match s {
            UiSound::Click | UiSound::Toggle | UiSound::Advance => {
                self.play_sfx_vol(Sfx::UiClick, 0.8)
            }
            UiSound::Choice => self.play_sfx(Sfx::UiClick),
            UiSound::Toast(ToastKind::Event | ToastKind::Warning) => self.play_sfx(Sfx::EventAlert),
            UiSound::Toast(_) => {}
        }
    }

    /// Per frame: fades, ducking, loop start/stop.
    pub fn update(&mut self, dt: f32, ducked: bool) {
        for c in self.cooldown.iter_mut() {
            *c = (*c - dt).max(0.0);
        }
        self.t += dt;
        self.limiter.advance(dt);
        self.mix.step(dt, ducked);
        self.mix.machine_want = 0.0;
        // a train still pulling in (10 s) follows the slider / `M` too, not only the next one
        for (i, g) in retuned_sfx(&self.mix, &mut self.sfx_applied, &self.sfx_vol) {
            if let Some(s) = &self.sfx[i] {
                set_sound_volume(s, g);
            }
        }
        self.mix.amb_want = [0.0; AMB_COUNT];
        for a in AmbLoop::ALL {
            let i = a as usize;
            let g = self.mix.amb_gain(a);
            let Some(s) = &self.amb[i] else { continue };
            if g > 0.001 {
                if !self.amb_playing[i] {
                    play_sound(
                        s,
                        PlaySoundParams {
                            looped: true,
                            volume: g,
                        },
                    );
                    self.amb_playing[i] = true;
                } else {
                    set_sound_volume(s, g);
                }
            } else if self.amb_playing[i] {
                stop_sound(s);
                self.amb_playing[i] = false;
            }
        }
        for t in Track::ALL {
            let i = t.index();
            let g = self.mix.music_gain(t);
            let Some(s) = &self.music[i] else { continue };
            if g > 0.001 {
                if !self.playing[i] {
                    play_sound(
                        s,
                        PlaySoundParams {
                            looped: true,
                            volume: g,
                        },
                    );
                    self.playing[i] = true;
                } else {
                    set_sound_volume(s, g);
                }
            } else if self.playing[i] {
                match quiet_track(self.mix.level[i], self.mix.muted) {
                    QuietTrack::Stop => {
                        stop_sound(s);
                        self.playing[i] = false;
                    }
                    // the music slider at zero mid-night: silent now, not at the next track
                    QuietTrack::Silence => set_sound_volume(s, 0.0),
                }
            }
        }
        for i in 0..2 {
            let g = self.mix.loop_gain(i);
            let Some(s) = &self.loops[i] else { continue };
            if g > 0.001 {
                if !self.loop_playing[i] {
                    play_sound(
                        s,
                        PlaySoundParams {
                            looped: true,
                            volume: g,
                        },
                    );
                    self.loop_playing[i] = true;
                } else {
                    set_sound_volume(s, g);
                }
            } else if self.loop_playing[i] {
                stop_sound(s);
                self.loop_playing[i] = false;
            }
        }
        let g = self.mix.rain_gain();
        if let Some(s) = &self.rain {
            if g > 0.001 {
                if !self.rain_playing {
                    play_sound(
                        s,
                        PlaySoundParams {
                            looped: true,
                            volume: g,
                        },
                    );
                    self.rain_playing = true;
                } else {
                    set_sound_volume(s, g);
                }
            } else if self.rain_playing {
                stop_sound(s);
                self.rain_playing = false;
            }
        }
    }
}

/// A playing music track whose gain dropped to (near) zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuietTrack {
    /// Faded out, or everything muted: stop it.
    Stop,
    /// Still the house track, only the music volume is at zero: keep it running, silent
    /// (it comes back where it is when the slider goes up again).
    Silence,
}

/// One-shots keep the volume they started at, so when the sound volume or the mute changed
/// since `applied`, the ones that may still ring (`last`: the volume each last started at,
/// 0 = never played) get their level at the new settings — `(index into Sfx::ALL, gain)`.
/// Empty when nothing changed; `applied` moves to the current settings.
fn retuned_sfx(
    mix: &Mix,
    applied: &mut (f32, bool),
    last: &[f32; SFX_COUNT],
) -> Vec<(usize, f32)> {
    let now = (mix.sfx_volume, mix.muted);
    if *applied == now {
        return Vec::new();
    }
    *applied = now;
    Sfx::ALL
        .into_iter()
        .filter(|s| last[*s as usize] > 0.0)
        .map(|s| (s as usize, mix.sfx_gain(s, last[s as usize])))
        .collect()
}

fn quiet_track(level: f32, muted: bool) -> QuietTrack {
    if level <= 0.0 || muted {
        QuietTrack::Stop
    } else {
        QuietTrack::Silence
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Turning the music off in the settings mid-night silences the playing track at once
    /// (it used to keep its old volume until the next track, i.e. the end of the night).
    #[test]
    fn music_off_in_the_settings_silences_the_playing_track_now() {
        let mut m = Mix {
            target: Some(Track::Calm),
            ..Default::default()
        };
        for _ in 0..200 {
            m.step(0.05, false);
        }
        assert!(m.music_gain(Track::Calm) > 0.001);
        m.music_volume = 0.0;
        m.step(0.05, false);
        let g = m.music_gain(Track::Calm);
        assert!(g <= 0.001);
        assert_eq!(
            quiet_track(m.level[Track::Calm.index()], m.muted),
            QuietTrack::Silence
        );
        assert_eq!(quiet_track(0.0, false), QuietTrack::Stop);
        assert_eq!(quiet_track(1.0, true), QuietTrack::Stop);
    }

    /// A one-shot still ringing (the 10 s train) follows the sound slider and `M` at once,
    /// once per change.
    #[test]
    fn ringing_one_shots_follow_the_sound_volume_and_mute() {
        let mut m = Mix::default();
        let mut applied = (m.sfx_volume, m.muted);
        let mut last = [0.0; SFX_COUNT];
        last[Sfx::TrainArrive as usize] = 0.9;
        assert!(retuned_sfx(&m, &mut applied, &last).is_empty(), "nothing changed");
        m.sfx_volume = 0.3;
        let r = retuned_sfx(&m, &mut applied, &last);
        let want = m.sfx_gain(Sfx::TrainArrive, 0.9);
        assert_eq!(r, vec![(Sfx::TrainArrive as usize, want)], "only what played");
        assert!(want > 0.001, "lowered, not silenced");
        assert!(retuned_sfx(&m, &mut applied, &last).is_empty(), "once per change");
        m.muted = true;
        assert_eq!(
            retuned_sfx(&m, &mut applied, &last),
            vec![(Sfx::TrainArrive as usize, 0.0)]
        );
        m.muted = false;
        assert_eq!(
            retuned_sfx(&m, &mut applied, &last),
            vec![(Sfx::TrainArrive as usize, want)],
            "unmuted: back at the slider's level"
        );
    }

    /// Lowering a slider (not to zero) mid-night turns down what is playing on the very next
    /// mix — music, ambience loops, the mini-game loops and the rain — with no fade or track
    /// change in between.
    #[test]
    fn lowering_the_volumes_applies_on_the_next_frame() {
        let mut a = Audio::silent();
        a.set_volumes(0.8, 0.8);
        a.set_music(Some(Track::Calm));
        a.set_rain(true);
        a.set_loops(1.0, 1.0);
        for _ in 0..200 {
            a.want_amb(AmbLoop::Soup, 1.0);
            a.update(0.05, false);
        }
        let m = &a.mix;
        let before = (
            m.music_gain(Track::Calm),
            m.amb_gain(AmbLoop::Soup),
            m.loop_gain(0),
            m.rain_gain(),
            m.sfx_gain(Sfx::DoorBell, 1.0),
        );
        assert!(before.0 > 0.0 && before.1 > 0.0 && before.2 > 0.0 && before.3 > 0.0);
        a.set_volumes(0.4, 0.4);
        a.want_amb(AmbLoop::Soup, 1.0);
        a.update(1.0 / 60.0, false);
        let m = &a.mix;
        let half = |now: f32, was: f32| (now - was * 0.5).abs() < 1e-4;
        assert!(half(m.music_gain(Track::Calm), before.0));
        assert!(half(m.amb_gain(AmbLoop::Soup), before.1));
        assert!(half(m.loop_gain(0), before.2));
        assert!(half(m.rain_gain(), before.3));
        assert!(half(m.sfx_gain(Sfx::DoorBell, 1.0), before.4));
    }

    fn one_hot(t: Track) -> [f32; TRACKS] {
        let mut l = [0.0; TRACKS];
        l[t.index()] = 1.0;
        l
    }

    #[test]
    fn crossfade_moves_between_tracks() {
        let mut m = Mix {
            target: Some(Track::Calm),
            ..Default::default()
        };
        for _ in 0..200 {
            m.step(0.05, false);
        }
        assert_eq!(m.level[Track::Calm as usize], 1.0);
        m.target = Some(Track::Rush);
        m.step(0.5, false);
        assert!(m.level[Track::Rush as usize] > 0.0);
        assert!(m.level[Track::Calm as usize] < 1.0);
        for _ in 0..200 {
            m.step(0.05, false);
        }
        assert_eq!(m.level[Track::Calm as usize], 0.0);
        assert_eq!(m.level[Track::Rush as usize], 1.0);
    }

    #[test]
    fn mute_and_duck() {
        let mut m = Mix {
            target: Some(Track::Menu),
            level: one_hot(Track::Menu),
            ..Default::default()
        };
        let full = m.music_gain(Track::Menu);
        for _ in 0..60 {
            m.step(0.05, true);
        }
        assert!(m.music_gain(Track::Menu) < full * 0.6);
        m.muted = true;
        assert_eq!(m.music_gain(Track::Menu), 0.0);
        assert_eq!(m.sfx_gain(Sfx::DoorBell, 1.0), 0.0);
    }

    #[test]
    fn dialogue_ducks_music_smoothly_and_comes_back() {
        let mut m = Mix {
            target: Some(Track::Calm),
            level: one_hot(Track::Calm),
            rain: 1.0,
            rain_level: 1.0,
            ..Default::default()
        };
        let (music, rain) = (m.music_gain(Track::Calm), m.rain_gain());
        // a fraction of a second in: on its way down, not cut
        m.step(0.1, true);
        let g = m.music_gain(Track::Calm);
        assert!(g < music && g > music * 0.7, "{g} vs {music}");
        for _ in 0..30 {
            m.step(1.0 / 60.0, true);
        }
        let low = m.music_gain(Track::Calm) / music;
        assert!((0.3..=0.35).contains(&low), "ducked to {low}");
        let rain_low = m.rain_gain() / rain;
        assert!(rain_low > 0.6 && rain_low < 0.9, "rain {rain_low}");
        // back up slower than it went down
        m.step(0.4, false);
        assert!(m.music_gain(Track::Calm) < music * 0.8);
        m.step(0.5, false);
        assert!((m.music_gain(Track::Calm) - music).abs() < 1e-4);
        // the user's volume still scales everything
        m.music_volume = 0.0;
        assert_eq!(m.music_gain(Track::Calm), 0.0);
    }

    #[test]
    fn jukebox_record_crossfades_at_its_volume() {
        let mut m = Mix {
            target: Some(Track::Calm),
            level: one_hot(Track::Calm),
            ..Default::default()
        };
        m.target = Some(Track::PianoTrio);
        m.track_volume[Track::PianoTrio.index()] = 0.7;
        // audible within 3 s (design §15 acceptance)
        for _ in 0..180 {
            m.step(1.0 / 60.0, false);
        }
        assert_eq!(m.level[Track::Calm.index()], 0.0);
        let full = MUSIC_BASE * m.music_volume;
        assert!((m.music_gain(Track::PianoTrio) - full * 0.7).abs() < 1e-4);
    }

    #[test]
    fn minigame_loops_follow_quickly() {
        let mut m = Mix {
            loop_target: [0.8, 0.0],
            ..Default::default()
        };
        m.step(0.25, false);
        assert!(m.loop_gain(0) > 0.0);
        m.loop_target = [0.0, 0.25];
        m.step(0.5, false);
        assert_eq!(m.loop_gain(0), 0.0);
        assert!(m.loop_gain(1) > 0.0);
    }

    #[test]
    fn ids_round_trip() {
        for s in Sfx::ALL {
            assert_eq!(Sfx::from_id(s.id()), Some(s));
            assert!(crate::content::SFX_IDS.contains(&s.id()), "{}", s.id());
        }
        for t in Track::ALL {
            assert_eq!(Track::from_id(t.id()), Some(t));
            assert!(crate::content::MUSIC_TRACKS.contains(&t.id()));
        }
        for a in AmbLoop::ALL {
            assert_eq!(AmbLoop::from_id(a.id()), Some(a));
            assert!(a.id().starts_with("amb_"));
            assert!(crate::content::SFX_IDS.contains(&a.id()), "{}", a.id());
        }
        for (i, s) in Sfx::ALL.iter().enumerate() {
            assert_eq!(*s as usize, i, "Sfx::ALL is in declaration order");
        }
    }

    /// Every CC0 id has its file in `assets/audio/cc0/` and a line in `assets/audio/CREDITS.md`,
    /// and nothing else sits in that folder (a stray file would ship uncredited).
    #[test]
    fn cc0_sounds_are_on_disk_and_credited() {
        let root = env!("CARGO_MANIFEST_DIR");
        let credits = std::fs::read_to_string(format!("{root}/assets/audio/CREDITS.md"))
            .expect("assets/audio/CREDITS.md");
        let ids: Vec<&str> = Sfx::ALL
            .iter()
            .filter(|s| s.is_cc0())
            .map(|s| s.id())
            .chain(AmbLoop::ALL.iter().filter(|a| a.is_cc0()).map(|a| a.id()))
            .collect();
        assert!(ids.len() >= 30);
        for id in &ids {
            let found = sound_paths(id)
                .iter()
                .filter(|p| p.starts_with(CC0_DIR))
                .any(|p| std::path::Path::new(&format!("{root}/{p}")).exists());
            assert!(found, "{id}: no file in {CC0_DIR}");
            assert!(
                credits.contains(&format!("`{id}.")),
                "{id}: not in CREDITS.md"
            );
            assert!(
                crate::content::SFX_IDS.contains(id),
                "{id}: not in content::SFX_IDS"
            );
        }
        for e in std::fs::read_dir(format!("{root}/{CC0_DIR}")).expect("cc0 dir") {
            let name = e.expect("entry").file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue; // .DS_Store and friends (git-ignored)
            }
            let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
            assert!(ids.contains(&stem), "{name}: no Sfx / AmbLoop uses it");
        }
        // the original sounds and the second batch stay in the generated pack
        assert!(!Sfx::DoorBell.is_cc0() && !Sfx::TrainPass.is_cc0());
        for s in [Sfx::TrainArrive, Sfx::Pour, Sfx::Star] {
            assert!(!s.is_cc0(), "{s:?}");
        }
        assert!(!AmbLoop::TrainInterior.is_cc0() && !AmbLoop::PlatformEvening.is_cc0());
    }

    /// The second batch (2026-12-10) is registered: tracks, one-shots, loops, content ids.
    #[test]
    fn second_batch_is_registered() {
        for id in [
            "mus_ending_light",
            "mus_ending_last_train",
            "mus_storm_night",
            "mus_stranger_333",
            "mus_franchise_nonstop",
            "mus_dawn_walk",
        ] {
            let t = Track::from_id(id).unwrap_or_else(|| panic!("{id}: no Track"));
            assert!(crate::content::MUSIC_TRACKS.contains(&id), "{id}");
            assert_eq!(Track::ALL[t.index()], t);
        }
        for id in [
            "sfx_train_arrive",
            "sfx_train_depart",
            "sfx_train_doors",
            "sfx_station_gong",
            "sfx_van_arrive",
            "sfx_drill",
            "sfx_ladder",
            "sfx_neon_on",
            "sfx_battery_click",
            "sfx_pour",
            "sfx_tea_pour",
            "sfx_mg_success",
            "ui_star",
        ] {
            let s = Sfx::from_id(id).unwrap_or_else(|| panic!("{id}: no Sfx"));
            assert!(!s.is_cc0(), "{id} is generated");
            assert!(crate::content::SFX_IDS.contains(&id), "{id}");
            // a one-shot cut loud (-16…-20 LUFS): its mix gain sits well under 1
            assert!(s.gain() > 0.0 && s.gain() <= 0.5, "{id}");
        }
        for id in ["amb_train_interior", "amb_platform_evening"] {
            let a = AmbLoop::from_id(id).unwrap_or_else(|| panic!("{id}: no AmbLoop"));
            assert!(!a.is_cc0());
            assert!(crate::content::SFX_IDS.contains(&id), "{id}");
            assert_eq!(sound_paths(id)[0], format!("assets/audio/sfx/{id}.ogg"));
        }
        // the big ones sit under the music, the UI-level ones lower still
        let m = Mix::default();
        for s in [Sfx::TrainArrive, Sfx::TrainDepart, Sfx::VanArrive] {
            assert!(s.gain() < Sfx::TrainPass.gain() * 0.5, "{s:?}");
        }
        assert!(Sfx::Star.gain() <= Sfx::Pour.gain());
        assert!(m.sfx_gain(Sfx::Star, 1.0) > 0.0);
        assert_eq!(Audio::FILES, TRACKS + 3 + SFX_COUNT + AMB_COUNT);
    }

    #[test]
    fn franchise_music_plays_softly_and_credits_keep_the_ending() {
        let mut m = Mix {
            target: Some(Track::Franchise),
            level: one_hot(Track::Franchise),
            ..Default::default()
        };
        let soft = m.music_gain(Track::Franchise);
        m.target = Some(Track::Calm);
        m.level = one_hot(Track::Calm);
        assert!(soft < m.music_gain(Track::Calm) * 0.8);
        assert_eq!(Track::for_credits(Some("light")), Track::EndingLight);
        assert_eq!(
            Track::for_credits(Some("last_train")),
            Track::EndingLastTrain
        );
        assert_eq!(Track::for_credits(Some("closed")), Track::Calm);
        assert_eq!(Track::for_credits(None), Track::Calm);
    }

    #[test]
    fn a_playing_track_glides_to_a_new_volume() {
        let mut m = Mix {
            target: Some(Track::StormNight),
            level: one_hot(Track::StormNight),
            ..Default::default()
        };
        let full = m.music_gain(Track::StormNight);
        // the storm's scene is over: the blackout plays it quietly — no jump
        m.track_volume[Track::StormNight.index()] = 0.6;
        m.step(0.1, false);
        let g = m.music_gain(Track::StormNight);
        assert!(g < full && g > full * 0.9, "{g} vs {full}");
        for _ in 0..120 {
            m.step(1.0 / 60.0, false);
        }
        assert!((m.music_gain(Track::StormNight) - full * 0.6).abs() < 1e-4);
    }

    #[test]
    fn a_cutscene_asking_for_the_track_on_keeps_its_level() {
        let mut a = Audio::silent();
        a.set_music_vol(Some(Track::StormNight), 0.55);
        a.request(&AudioRequest::Music {
            track: Some("mus_storm_night".into()),
        });
        assert_eq!(a.mix.track_volume[Track::StormNight.index()], 0.55);
        a.request(&AudioRequest::Music {
            track: Some("mus_stranger_333".into()),
        });
        assert_eq!(a.music(), Some(Track::Stranger333));
        assert_eq!(a.mix.track_volume[Track::Stranger333.index()], 1.0);
        a.request(&AudioRequest::Music { track: None });
        assert_eq!(a.music(), None);
    }

    #[test]
    fn generated_pack_comes_before_cc0() {
        let p = sound_paths("sfx_oven_ding");
        assert_eq!(p[0], "assets/audio/sfx/sfx_oven_ding.wav");
        assert!(p.iter().position(|x| x.starts_with(CC0_DIR)) > Some(0));
        assert_eq!(
            sound_paths("amb_storm")[0],
            "assets/audio/sfx/amb_storm.ogg"
        );
    }

    #[test]
    fn ambience_loops_fade_and_never_stack() {
        let mut m = Mix::default();
        // three pots ask for the soup: still one loop, at the loudest ask
        for want in [0.3, 1.0, 0.5] {
            let w = &mut m.amb_want[AmbLoop::Soup as usize];
            *w = w.max(want);
        }
        m.step(0.3, false);
        let g = m.amb_gain(AmbLoop::Soup);
        assert!(
            g > 0.0 && g < m.amb_gain_full(AmbLoop::Soup),
            "fades in, {g}"
        );
        for _ in 0..120 {
            m.step(1.0 / 60.0, false);
        }
        assert!((m.amb_level[AmbLoop::Soup as usize] - 1.0).abs() < 1e-4);
        // nobody asks any more: it fades out, not cut
        m.amb_want = [0.0; AMB_COUNT];
        m.step(0.4, false);
        let l = m.amb_level[AmbLoop::Soup as usize];
        assert!(l > 0.5 && l < 1.0, "{l}");
        m.step(2.0, false);
        assert_eq!(m.amb_gain(AmbLoop::Soup), 0.0);
        // a cutscene holds the storm wind until it lets go
        m.amb_hold[AmbLoop::Storm as usize] = 0.8;
        m.step(3.0, false);
        assert!((m.amb_level[AmbLoop::Storm as usize] - 0.8).abs() < 1e-4);
        // the player's volume and the mute still rule
        m.sfx_volume = 0.0;
        assert_eq!(m.amb_gain(AmbLoop::Storm), 0.0);
        m.sfx_volume = 0.8;
        m.muted = true;
        assert_eq!(m.amb_gain(AmbLoop::Storm), 0.0);
    }

    #[test]
    fn cutscene_requests_hold_a_loop() {
        let mut a = Audio::silent();
        a.request(&AudioRequest::Sfx {
            id: "amb_storm".into(),
            volume: 0.7,
        });
        assert_eq!(a.mix.amb_hold[AmbLoop::Storm as usize], 0.7);
        a.want_amb(AmbLoop::CatPurr, 0.4);
        a.want_amb(AmbLoop::CatPurr, 0.2);
        assert_eq!(a.mix.amb_want[AmbLoop::CatPurr as usize], 0.4);
        a.update(0.5, false);
        // asks last one frame; a hold stays
        assert_eq!(a.mix.amb_want, [0.0; AMB_COUNT]);
        assert!(a.mix.amb_level[AmbLoop::CatPurr as usize] > 0.0);
        a.request(&AudioRequest::Sfx {
            id: "amb_storm".into(),
            volume: 0.0,
        });
        assert_eq!(a.mix.amb_hold[AmbLoop::Storm as usize], 0.0);
        // a scene's end lets every loop it held go
        a.request(&AudioRequest::Sfx {
            id: "amb_train_interior".into(),
            volume: 0.8,
        });
        a.request(&AudioRequest::Sfx {
            id: "amb_platform_evening".into(),
            volume: 0.6,
        });
        assert_eq!(a.mix.amb_hold[AmbLoop::TrainInterior as usize], 0.8);
        a.request(&AudioRequest::ReleaseLoops);
        assert_eq!(a.mix.amb_hold, [0.0; AMB_COUNT]);
    }

    /// A mini-game's success jingle dips the music gently for its length, then it comes back;
    /// dialogue still ducks deeper.
    #[test]
    fn a_sting_dips_the_music_and_it_comes_back() {
        let mut a = Audio::silent();
        a.set_music(Some(Track::Calm));
        for _ in 0..100 {
            a.update(0.05, false);
        }
        let full = a.mix.music_gain(Track::Calm);
        a.play_sfx(Sfx::MgSuccess);
        a.update(0.05, false);
        let g = a.mix.music_gain(Track::Calm);
        assert!(g < full && g > full * 0.85, "a dip, not a cut: {g} vs {full}");
        for _ in 0..20 {
            a.update(0.05, false);
        }
        let low = a.mix.music_gain(Track::Calm);
        assert!((low / full - STING_DUCK).abs() < 0.02, "{low} vs {full}");
        // dialogue on top: deeper
        for _ in 0..10 {
            a.update(0.05, true);
        }
        assert!(a.mix.music_gain(Track::Calm) < low);
        // the sting (2 s) is over and no dialogue: back to full within a second or two
        for _ in 0..40 {
            a.update(0.05, false);
        }
        assert!((a.mix.music_gain(Track::Calm) - full).abs() < 1e-4);
        // a plain one-shot doesn't duck
        a.play_sfx(Sfx::CupSaucer);
        a.update(0.05, false);
        assert!((a.mix.music_gain(Track::Calm) - full).abs() < 1e-4);
    }

    /// The rain on the window follows the weather's level (a light rain is lighter than a
    /// downpour), and the bool switch the cutscenes use still means "full rain".
    #[test]
    fn rain_level_follows_the_weather() {
        let mut a = Audio::silent();
        a.set_rain_level(0.6);
        for _ in 0..100 {
            a.update(0.05, false);
        }
        assert!((a.mix.rain_level - 0.6).abs() < 1e-6, "{}", a.mix.rain_level);
        a.set_rain(true);
        for _ in 0..100 {
            a.update(0.05, false);
        }
        assert_eq!(a.mix.rain_level, 1.0);
        a.set_rain_level(0.6);
        a.update(0.05, false);
        assert!(a.mix.rain_level < 1.0 && a.mix.rain_level > 0.9, "eases down");
    }

    /// The espresso machine working keeps the steam loop at its own low level under the
    /// mini-game's, and it stops when nobody asks.
    #[test]
    fn the_machine_steams_while_asked() {
        let mut a = Audio::silent();
        for _ in 0..20 {
            a.want_machine(0.2);
            a.set_loops(0.0, 0.0);
            a.update(0.05, false);
        }
        assert!((a.mix.loop_level[0] - 0.2).abs() < 1e-6);
        // the mini-game's held wand is louder: it wins
        for _ in 0..20 {
            a.want_machine(0.2);
            a.set_loops(1.0, 0.0);
            a.update(0.05, false);
        }
        assert_eq!(a.mix.loop_level[0], 1.0);
        for _ in 0..20 {
            a.set_loops(0.0, 0.0);
            a.update(0.05, false);
        }
        assert_eq!(a.mix.loop_level[0], 0.0);
    }

    /// Muted (hidden runs) the log still says what would be heard; café sounds give way on a
    /// busy moment and wait out their own gap, the player's own never do.
    #[test]
    fn the_log_counts_what_would_play_and_what_gives_way() {
        let mut a = Audio::silent();
        a.toggle_mute();
        a.start_log();
        a.set_clock(Some(42));
        a.play_event(Sfx::DoorBell, 0.6);
        a.play_event(Sfx::DoorBell, 0.6); // the bell's own gap
        // four café sounds may start in a moment, the fifth waits
        for s in [Sfx::CashRegister, Sfx::CupSaucer, Sfx::KnockBox, Sfx::TeaPour] {
            a.play_event(s, 0.7);
        }
        a.play_event(Sfx::PotLid, 0.5); // too busy
        a.play_ambient(Sfx::BottleClink, 0.4); // the room tone goes first
        a.play_sfx(Sfx::UiClick); // the player's own: always
        let l = &a.log().unwrap().entries;
        let held: Vec<_> = l.iter().map(|e| (e.sfx, e.held)).collect();
        assert_eq!(
            held,
            vec![
                (Sfx::DoorBell, None),
                (Sfx::DoorBell, Some(Held::Cooldown)),
                (Sfx::CashRegister, None),
                (Sfx::CupSaucer, None),
                (Sfx::KnockBox, None),
                (Sfx::TeaPour, Some(Held::Density)),
                (Sfx::PotLid, Some(Held::Density)),
                (Sfx::BottleClink, Some(Held::Voices)),
                (Sfx::UiClick, None),
            ]
        );
        assert!(l.iter().all(|e| e.clock == Some(42)));
        // headroom: later café sounds in the pile come in softer
        assert_eq!(l[0].volume, 0.6);
        assert!(l[4].volume < 0.7 * 0.9, "{}", l[4].volume);
        // the moment passes: the bell may ring again
        for _ in 0..30 {
            a.update(0.1, false);
        }
        a.play_event(Sfx::DoorBell, 0.6);
        assert_eq!(a.log().unwrap().entries.last().unwrap().held, None);
        assert_eq!(a.voices(), 1);
    }

    /// Every sound has a length, and the table matches the CC0 files on disk (the generated
    /// pack isn't in the repository; its lengths were measured the same day).
    #[test]
    fn sound_lengths_match_the_files() {
        for s in Sfx::ALL {
            assert!(s.secs() > 0.1 && s.secs() <= 12.0, "{s:?}");
            if !s.is_cc0() {
                continue;
            }
            let root = env!("CARGO_MANIFEST_DIR");
            let path = sound_paths(s.id())
                .into_iter()
                .filter(|p| p.starts_with(CC0_DIR) && p.ends_with(".wav"))
                .map(|p| format!("{root}/{p}"))
                .find(|p| std::path::Path::new(p).exists());
            let Some(path) = path else { continue };
            let secs = wav_secs(&std::fs::read(&path).unwrap());
            assert!((secs - s.secs()).abs() < 0.05, "{s:?}: {secs} vs {}", s.secs());
        }
    }

    /// Length of a PCM WAV (RIFF: the `fmt ` byte rate, the `data` size).
    fn wav_secs(b: &[u8]) -> f32 {
        let u32le = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let (mut i, mut rate, mut data) = (12, 0, 0);
        while i + 8 <= b.len() {
            let (id, len) = (&b[i..i + 4], u32le(i + 4) as usize);
            if id == b"fmt " {
                rate = u32le(i + 16);
            } else if id == b"data" {
                data = len;
            }
            i += 8 + len + (len & 1);
        }
        data as f32 / rate.max(1) as f32
    }

    /// Loudness sanity: the one-shots heard during a night sit together. Integrated loudness
    /// of each file (ffmpeg `ebur128`, 2026-12-17; the generated pack isn't in the repository)
    /// plus its mix gain and the volume the café plays it at — within a 7 dB band, and the
    /// room tone below the café's own sounds.
    #[test]
    fn cafe_one_shots_sit_together() {
        let lufs = |s: Sfx| match s {
            Sfx::DoorBell => -13.6,
            Sfx::CashRegister => -22.3,
            Sfx::CupSaucer => -16.9,
            Sfx::TrainPass => -24.0,
            Sfx::StationGong => -15.9,
            Sfx::TeaPour => -20.4,
            Sfx::PotLid | Sfx::BottleClink => -24.0,
            Sfx::OvenDing => -24.0,
            Sfx::FridgeDoor => -23.0,
            Sfx::PageFlip => -24.7,
            Sfx::Footsteps => -35.6,
            _ => f32::NAN,
        };
        let db = |s: Sfx, vol: f32| lufs(s) + 20.0 * (s.gain() * vol).log10();
        // the café's own (sim events at the volumes `screens::game::sound` plays them)
        let cafe = [
            db(Sfx::DoorBell, 0.6),
            db(Sfx::CashRegister, 0.7),
            db(Sfx::CupSaucer, 0.7),
            db(Sfx::TrainPass, 1.0),
            db(Sfx::StationGong, 0.55),
            db(Sfx::TeaPour, 0.8),
            db(Sfx::PotLid, 0.9),
            db(Sfx::OvenDing, 0.8),
            db(Sfx::FridgeDoor, 0.8),
        ];
        let hi = cafe.iter().cloned().fold(f32::MIN, f32::max);
        let lo = cafe.iter().cloned().fold(f32::MAX, f32::min);
        assert!(hi - lo <= 7.0, "{cafe:?}");
        assert!(cafe.iter().all(|d| (-33.0..=-24.0).contains(d)), "{cafe:?}");
        // the room tone (upper end of its volume range) under the quietest café sound… almost
        let room = [
            db(Sfx::CupSaucer, 0.45),
            db(Sfx::BottleClink, 0.5),
            db(Sfx::PageFlip, 0.4),
        ];
        for r in room {
            assert!(r < hi - 3.0, "{r} vs {hi}");
        }
    }

    #[test]
    fn soft_clip_leaves_normal_levels_alone_and_never_clips() {
        for x in [-0.8f32, -0.5, 0.0, 0.3, 0.8] {
            assert_eq!(quad_snd::soft_clip(x), x);
        }
        let mut last = 0.0;
        for i in 0..400 {
            let x = i as f32 * 0.01;
            let y = quad_snd::soft_clip(x);
            // under full scale (f32 rounds to it only far past the knee)
            assert!(y <= 1.0 && y >= last, "{x}: {y}");
            if x < 1.2 {
                assert!(y < 0.999, "{x}: {y}");
            }
            assert_eq!(quad_snd::soft_clip(-x), -y);
            last = y;
        }
        // smooth at the knee (same slope on both sides)
        let k = quad_snd::SOFT_KNEE;
        let d = (quad_snd::soft_clip(k + 1e-3) - quad_snd::soft_clip(k)) / 1e-3;
        assert!((d - 1.0).abs() < 0.02, "{d}");
    }
}
