//! (`test_time`, `test_weather`) The same light at every launch, to compare picture settings: the
//! game's clock is set to a time of day and stopped there, and one weather is held, once the
//! player's character has been in the game for a moment. Both are off unless asked for, and can
//! be changed while playing (VR menu: Settings > Advanced > Light for tests). Off, the clock and
//! the weather go on by themselves at once.
//!
//! While a cutscene of the game's plays, both are the game's; they are set again after it. The
//! mod has no sure sign of a mission, and a mission may need its own time or weather: the menu's
//! text says to turn these off for missions. Nor has it one of a loading screen: it waits until
//! the character has been there for [`SETTLE_US`].
//!
//! The settings and what was last asked of the game are kept here; the script's run
//! ([`step`], lib.rs `tick`) does the asking, through VIper (`set_clock`, `freeze_clock`,
//! `set_weather`, `clear_weather`).

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use viper::Game;
use viper_rt::layout::game::WEATHER_NAMES;

/// The character has to be in the game this long (us) before anything is set.
const SETTLE_US: u64 = 3_000_000;
/// Every this many runs of the script the clock and the weather are looked at again (a loaded
/// save brings its own).
const LOOK_EVERY: u32 = 64;
/// The VR menu's weathers, by their number there (1, 2, 3).
const MENU_WEATHERS: [&str; 3] = ["Clear", "Overcast", "Rain"];

/// The time asked for: the minute of the day + 1 (0: the clock runs).
static TIME: AtomicU32 = AtomicU32::new(0);
/// The weather asked for: its name's hash (0: it changes by itself).
static WEATHER: AtomicU32 = AtomicU32::new(0);
/// What the game was last asked for, as the two above; a weather the game refused (not asked
/// again); since when the character is there (us, 0: it is not); and the runs counted.
static SET_TIME: AtomicU32 = AtomicU32::new(0);
static SET_WEATHER: AtomicU32 = AtomicU32::new(0);
static REFUSED: AtomicU32 = AtomicU32::new(0);
static THERE_US: AtomicU64 = AtomicU64::new(0);
static RUNS: AtomicU32 = AtomicU32::new(0);

fn is_off(word: &str) -> bool {
    ["", "off", "false", "no"]
        .iter()
        .any(|w| word.eq_ignore_ascii_case(w))
}

/// `test_time` as the file has it: `Some(None)` off (an empty word, or "off"), `Some(Some(..))`
/// an hour and a minute ("HH:MM", "H:MM"), `None` a word that is neither.
pub fn parse_time(word: &str) -> Option<Option<(u32, u32)>> {
    let w = word.trim().trim_matches('"').trim();
    if is_off(w) {
        return Some(None);
    }
    let (h, m) = w.split_once(':')?;
    let digits = |s: &str, most: usize| {
        (!s.is_empty() && s.len() <= most && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    let (h, m) = (digits(h.trim(), 2)?, digits(m.trim(), 2)?);
    (h < 24 && m < 60).then_some(Some((h, m)))
}

/// `test_weather` as the file has it: `Ok(None)` off, `Ok(Some(..))` one of VIper's weathers
/// (its hash and its name as VIper writes it; any case in the file), `Err` a name VIper does not
/// know.
pub fn parse_weather(word: &str) -> core::result::Result<Option<(u32, &'static str)>, ()> {
    let w = word.trim().trim_matches('"').trim();
    if is_off(w) {
        return Ok(None);
    }
    WEATHER_NAMES
        .iter()
        .find(|(_, name)| name.eq_ignore_ascii_case(w))
        .map(|&(hash, name)| Some((hash, name)))
        .ok_or(())
}

fn name_of(hash: u32) -> &'static str {
    WEATHER_NAMES
        .iter()
        .find(|(h, _)| *h == hash)
        .map_or("?", |&(_, name)| name)
}

/// VIper's names, for the log line of a name that is not one.
pub fn names() -> alloc::string::String {
    let mut s = alloc::string::String::new();
    for (i, (_, name)) in WEATHER_NAMES.iter().enumerate() {
        if i > 0 {
            s += ", ";
        }
        s += name;
    }
    s
}

/// A time of day as it is kept: the minute of the day + 1 (0: the clock runs).
fn kept_time(time: Option<(u32, u32)>) -> u32 {
    time.map_or(0, |(h, m)| (h.min(23) * 60 + m.min(59)) + 1)
}

/// The same from the VR menu's number.
fn kept_value(v: f32) -> u32 {
    if v.is_finite() && v >= 0.5 {
        ((v + 0.5) as u32).clamp(1, 24 * 60)
    } else {
        0
    }
}

/// The VR menu's number of a weather: 0 (changes), 1 (clear), 2 (overcast), 3 (rain). Another
/// weather of the file is the nearest of these in kind: dry and bright, dry and grey, or wet.
fn weather_kind(hash: u32) -> f32 {
    if hash == 0 {
        return 0.0;
    }
    match WEATHER_NAMES.iter().position(|(h, _)| *h == hash) {
        // (Sunny, Clear.)
        Some(0 | 1) => 1.0,
        // (Misty, Fog, Clouds, Overcast, Dark overcast.)
        Some(2..=6) => 2.0,
        _ => 3.0,
    }
}

/// The weather (its hash, 0: none) of the VR menu's number.
fn weather_of(v: f32) -> u32 {
    let k = if v.is_finite() { (v + 0.5) as usize } else { 0 };
    k.checked_sub(1)
        .and_then(|i| MENU_WEATHERS.get(i))
        .and_then(|name| parse_weather(name).ok().flatten())
        .map_or(0, |(hash, _)| hash)
}

pub fn set_time(time: Option<(u32, u32)>) {
    TIME.store(kept_time(time), Ordering::Relaxed);
}

pub fn set_weather(hash: Option<u32>) {
    WEATHER.store(hash.unwrap_or(0), Ordering::Relaxed);
}

/// For the VR menu: 0 (the clock runs) or the minute of the day + 1.
pub fn time_value() -> f32 {
    TIME.load(Ordering::Relaxed) as f32
}

pub fn set_time_value(v: f32) {
    TIME.store(kept_value(v), Ordering::Relaxed);
}

/// For the VR menu ([`weather_kind`]).
pub fn weather_value() -> f32 {
    weather_kind(WEATHER.load(Ordering::Relaxed))
}

pub fn set_weather_value(v: f32) {
    WEATHER.store(weather_of(v), Ordering::Relaxed);
}

fn hour_minute(v: u32) -> (u32, u32) {
    let minutes = v.saturating_sub(1).min(24 * 60 - 1);
    (minutes / 60, minutes % 60)
}

/// VR off, or the mod unloads: what this mod set is given back to the game (a clock it stopped
/// runs again, a weather it holds is let go), and nothing else is touched. The settings stay:
/// with VR on again the script's next runs set them anew.
pub fn release(g: &Game<'_>) {
    let time = SET_TIME.swap(0, Ordering::Relaxed);
    let weather = SET_WEATHER.swap(0, Ordering::Relaxed);
    let held = weather != 0 && REFUSED.swap(0, Ordering::Relaxed) != weather;
    if time != 0 {
        g.freeze_clock(false);
    }
    if held {
        g.clear_weather();
    }
    if time != 0 || held {
        viper::log!(
            "vr light: VR is off: the clock runs and the weather changes by themselves again (clock {}, weather {})",
            if time != 0 { "let go" } else { "was not ours" },
            if held { "let go" } else { "was not ours" }
        );
    }
}

/// One run of the script (not a per-frame hook path: the log lines here are one for each change).
/// `there`: the player's character is in the game and alive; `in_scene`: a cutscene of the
/// game's plays.
pub fn step(g: &Game<'_>, there: bool, in_scene: bool, now_us: u64) {
    let (had_time, had_weather) = (
        SET_TIME.load(Ordering::Relaxed),
        SET_WEATHER.load(Ordering::Relaxed),
    );
    let (time, weather) = (
        TIME.load(Ordering::Relaxed),
        WEATHER.load(Ordering::Relaxed),
    );
    if time | weather | had_time | had_weather == 0 {
        return;
    }
    // Only once the character has been there for a moment (not while a save loads).
    let since = THERE_US.load(Ordering::Relaxed);
    if !there {
        THERE_US.store(0, Ordering::Relaxed);
    } else if since == 0 {
        THERE_US.store(now_us.max(1), Ordering::Relaxed);
    }
    let settled = there && since != 0 && now_us.saturating_sub(since) >= SETTLE_US;
    // A cutscene: the clock and the weather are the game's while it plays.
    let (time, weather) = if in_scene { (0, 0) } else { (time, weather) };
    if !settled && !in_scene {
        return;
    }
    let why = if in_scene {
        " (a cutscene plays: they are the game's until it is over)"
    } else {
        ""
    };
    let look = RUNS
        .fetch_add(1, Ordering::Relaxed)
        .is_multiple_of(LOOK_EVERY);
    if time != had_time {
        SET_TIME.store(time, Ordering::Relaxed);
        if time == 0 {
            g.freeze_clock(false);
            viper::log!("vr light: test_time: the clock runs by itself again{why}");
        } else {
            let (h, m) = hour_minute(time);
            match g.set_clock(h, m) {
                Ok(()) => {
                    g.freeze_clock(true);
                    viper::log!(
                        "vr light: test_time: the clock is set to {h:02}:{m:02} and stopped"
                    );
                }
                Err(e) => viper::log!("vr light: test_time {h:02}:{m:02}: not set: {e}"),
            }
        }
    } else if time != 0 && look {
        // A loaded save brought its own time: set again, with no line (it is no change).
        let (h, m) = hour_minute(time);
        if g.clock() != (h, m) || !g.is_clock_frozen() {
            let _ = g.set_clock(h, m);
            g.freeze_clock(true);
        }
    }
    if weather != had_weather {
        SET_WEATHER.store(weather, Ordering::Relaxed);
        if weather == 0 {
            if REFUSED.swap(0, Ordering::Relaxed) != had_weather {
                g.clear_weather();
            }
            viper::log!("vr light: test_weather: the weather changes by itself again{why}");
        } else {
            match g.set_weather(weather) {
                Ok(()) => {
                    REFUSED.store(0, Ordering::Relaxed);
                    viper::log!("vr light: test_weather: {} is held", name_of(weather));
                }
                Err(e) => {
                    REFUSED.store(weather, Ordering::Relaxed);
                    viper::log!(
                        "vr light: test_weather: {} is not held, and nothing is done: {e}",
                        name_of(weather)
                    );
                }
            }
        }
    } else if weather != 0
        && look
        && REFUSED.load(Ordering::Relaxed) != weather
        && g.held_weather() != Some(weather)
    {
        let _ = g.set_weather(weather);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_of_the_file() {
        assert_eq!(parse_time(""), Some(None));
        assert_eq!(parse_time(" \"\" "), Some(None));
        assert_eq!(parse_time("off"), Some(None));
        assert_eq!(parse_time("09:00"), Some(Some((9, 0))));
        assert_eq!(parse_time("\"18:30\""), Some(Some((18, 30))));
        assert_eq!(parse_time("7:05"), Some(Some((7, 5))));
        assert_eq!(parse_time("23:59"), Some(Some((23, 59))));
        assert_eq!(parse_time("00:00"), Some(Some((0, 0))));
        for bad in [
            "24:00", "12:60", "12", "noon", "12:3a", "-1:00", "12:", ":30", "123:00", "+9:00",
        ] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_weather_of_the_file() {
        assert_eq!(parse_weather(""), Ok(None));
        assert_eq!(parse_weather("off"), Ok(None));
        assert_eq!(parse_weather("Clear"), Ok(Some((0x36A8_3D84, "Clear"))));
        assert_eq!(parse_weather(" \"rain\" "), Ok(Some((0x54A6_9840, "Rain"))));
        assert_eq!(
            parse_weather("dark overcast").map(|w| w.map(|w| w.1)),
            Ok(Some("Dark overcast"))
        );
        assert_eq!(parse_weather("Snow"), Err(()));
        assert!(names().starts_with("Sunny, Clear, ") && names().contains("Rain"));
        // The menu's three are weathers VIper knows.
        for name in MENU_WEATHERS {
            assert!(parse_weather(name).is_ok_and(|w| w.is_some()), "{name}");
        }
    }

    #[test]
    fn the_menus_numbers_and_the_files_words_are_the_same_settings() {
        // (Nothing of the settings themselves is written here: the menu's tests read them.)
        assert_eq!(kept_time(Some((18, 30))), 1111);
        assert_eq!(hour_minute(1111), (18, 30));
        assert_eq!(kept_time(Some((0, 0))), 1);
        assert_eq!(hour_minute(1), (0, 0));
        assert_eq!(kept_time(None), 0);
        assert_eq!(hour_minute(kept_value(541.0)), (9, 0));
        assert_eq!(hour_minute(kept_value(99_999.0)), (23, 59));
        assert_eq!(kept_value(f32::NAN), 0);
        assert_eq!(kept_value(0.0), 0);
        for (v, name) in [(1.0, "Clear"), (2.0, "Overcast"), (3.0, "Rain")] {
            assert_eq!(name_of(weather_of(v)), name);
            assert_eq!(weather_kind(weather_of(v)), v);
        }
        // Another weather of the file is shown as the nearest in kind.
        for (name, v) in [("Sunny", 1.0), ("Fog", 2.0), ("Thunderstorm", 3.0)] {
            let hash = parse_weather(name).unwrap().unwrap().0;
            assert_eq!(weather_kind(hash), v, "{name}");
        }
        assert_eq!(weather_of(9.0), 0);
        assert_eq!(weather_of(0.0), 0);
        assert_eq!(weather_kind(0), 0.0);
    }
}
