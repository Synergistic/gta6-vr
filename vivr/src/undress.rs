//! (`hide_clothes`) The clothes come off while VR is on, and go back on after.
//!
//! pose.rs puts the body's bones away at the wrists, but the game does not draw the clothes from
//! those bones (body.rs, scan.rs): seen in a headset on 2026-12-31, the body went and the clothes
//! stayed, in the way. So with `hide_clothes` every item of what the player wears is taken off by
//! the game's own command, and the outfit is put back on when it goes off (the setting, the VR
//! view, a scene). Seen on 2026-12-31: of 43 items only one came off; the log now names each.
//!
//! What was worn is also written to the mod's store, with the ped's model: a game closed while
//! undressed (or saved so) dresses the same character again at the next start.
//!
//! Everything here runs from the timer, a few times a second at most; it logs each change.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU8, Ordering};

use viper::appearance::{Item, Outfit};
use viper::{Game, ScriptHandle};

/// The store's keys: what was worn (`hash:variant` with commas between) and the ped's model.
const KEY_ITEMS: &str = "clothes.outfit";
const KEY_MODEL: &str = "clothes.model";
/// Between two looks at what the ped wears, and between two changes of mind (us).
const LOOK_US: u64 = 2_000_000;
/// The last dressing: 0 none asked, 1 under way, 2 done, 3 failed.
static DRESSING: AtomicU8 = AtomicU8::new(0);

#[derive(Default)]
pub struct Undress {
    /// What the ped wore, to put back on; the ped and its model.
    worn: Vec<Item>,
    ped: Option<ScriptHandle>,
    model: u64,
    /// The clothes are off (or coming off).
    off: bool,
    /// What stays on the ped with everything taken off (sorted; `None`: not looked at yet).
    stays: Option<Vec<Item>>,
    /// When it last changed or looked, and whether the store was looked at for an outfit a
    /// closed game left behind.
    at: u64,
    recovered: bool,
}

/// `hash:variant,hash:variant`.
pub fn write(items: &[Item]) -> String {
    let mut s = String::new();
    for (i, it) in items.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&alloc::format!("{:08x}:{}", it.hash, it.variant));
    }
    s
}

/// What [`write`] wrote. `None`: not that, or nothing.
pub fn read(s: &str) -> Option<Vec<Item>> {
    let mut out = Vec::new();
    for part in s.split(',') {
        let (h, v) = part.trim().split_once(':')?;
        out.push(Item {
            hash: u32::from_str_radix(h, 16).ok()?,
            variant: v.parse().ok()?,
        });
    }
    (!out.is_empty() && out.len() <= 255).then_some(out)
}

/// The items of `now` that `stays` does not hold: something the game has put on the ped since.
pub fn put_on_since(now: &[Item], stays: &[Item]) -> usize {
    now.iter().filter(|i| !stays.contains(i)).count()
}

fn wears(g: &Game<'_>, ped: &viper::Ped<'_>) -> Option<Vec<Item>> {
    let o = Outfit::of(g, ped).ok()?;
    let mut items = o.items(g);
    o.release(g);
    items.sort_unstable_by_key(|i| (i.hash, i.variant));
    Some(items)
}

fn dress(g: &Game<'_>, ped: &viper::Ped<'_>, items: &[Item]) -> bool {
    let Ok(o) = Outfit::new(g) else { return false };
    for &i in items {
        if o.add(g, i).is_err() {
            o.release(g);
            return false;
        }
    }
    DRESSING.store(1, Ordering::Relaxed);
    let r = o.apply(g, ped, |g, r| {
        match r {
            Ok(()) => {
                DRESSING.store(2, Ordering::Relaxed);
                let s = g.store();
                s.remove(KEY_ITEMS);
                s.remove(KEY_MODEL);
                viper::log!("vr clothes: the clothes are back on");
            }
            Err(e) => {
                DRESSING.store(3, Ordering::Relaxed);
                viper::log!("vr clothes: the clothes did not go back on ({e}); it is tried again");
            }
        }
        Ok(())
    });
    // (The game dresses from a copy of its own.)
    o.release(g);
    if r.is_err() {
        DRESSING.store(3, Ordering::Relaxed);
    }
    r.is_ok()
}

impl Undress {
    /// From the timer. `want`: the clothes are to be off now. `now`: the clock, us.
    pub fn tick(&mut self, g: &Game<'_>, want: bool, now: u64) {
        if now.saturating_sub(self.at) < LOOK_US && self.at != 0 {
            return;
        }
        let Ok(me) = g.player() else { return };
        let Ok(handle) = me.entity().handle() else {
            return;
        };
        let Ok(model) = me.entity().model().map(|m| m.hash()) else {
            return;
        };
        self.at = now.max(1);
        // An outfit a closed game left in the store: this character's, to wear again.
        if !self.recovered {
            self.recovered = true;
            let s = g.store();
            let kept = s.get(KEY_ITEMS).and_then(|v| read(&v));
            let same = s.get(KEY_MODEL).and_then(|m| m.trim().parse::<u64>().ok()) == Some(model);
            if let (Some(items), true) = (kept, same) {
                viper::log!(
                    "vr clothes: the game was closed with the clothes off: {} items to put back on",
                    items.len()
                );
                (self.worn, self.ped, self.model) = (items, Some(handle), model);
                self.off = true;
                self.stays = None;
            }
        }
        // Another character now: the first one's clothes go back on it, if it is still there.
        if self.off && self.ped != Some(handle) {
            if let Some(old) = self.ped.and_then(|h| g.ped_from_handle(h)) {
                dress(g, &old, &self.worn);
            }
            viper::log!("vr clothes: another character; the first one is dressed again");
            self.off = false;
            self.worn.clear();
            return;
        }
        if want && !self.off {
            // Not while the clothes are still going back on: what is worn then is not all of it.
            let dressing = DRESSING.load(Ordering::Relaxed);
            if dressing == 1 {
                return;
            }
            let Some(mut items) = wears(g, &me) else {
                return;
            };
            if dressing == 3 && !self.worn.is_empty() && self.ped == Some(handle) {
                // They never went back on: what was kept is still the outfit.
                for i in &items {
                    let _ = me.take_off(i.hash);
                }
                items = core::mem::take(&mut self.worn);
            }
            if items.is_empty() {
                return;
            }
            let s = g.store();
            let _ = s.set(KEY_ITEMS, write(&items));
            let _ = s.set(KEY_MODEL, model);
            for i in &items {
                let _ = me.take_off(i.hash);
            }
            viper::log!(
                "vr clothes: {} items taken off (kept, to put back on): {}",
                items.len(),
                write(&items)
            );
            (self.worn, self.ped, self.model) = (items, Some(handle), model);
            self.off = true;
            self.stays = None;
        } else if want {
            // Off already: has the game dressed the ped since (a mission, a shop)?
            let Some(now_on) = wears(g, &me) else { return };
            match &self.stays {
                None => {
                    // (A dressing left under way, as after a scene, may still land: off again.)
                    for i in &now_on {
                        let _ = me.take_off(i.hash);
                    }
                    let Some(left) = wears(g, &me) else { return };
                    viper::log!(
                        "vr clothes: {} items stay on with the clothes off: {}",
                        left.len(),
                        write(&left)
                    );
                    self.stays = Some(left);
                }
                Some(stays) if put_on_since(&now_on, stays) > 0 => {
                    viper::log!(
                        "vr clothes: the game dressed the character anew ({} items): those are kept now, and taken off",
                        now_on.len()
                    );
                    let s = g.store();
                    let _ = s.set(KEY_ITEMS, write(&now_on));
                    for i in &now_on {
                        let _ = me.take_off(i.hash);
                    }
                    self.worn = now_on;
                    self.stays = None;
                }
                Some(_) => {}
            }
        } else if self.off {
            if DRESSING.load(Ordering::Relaxed) == 1 {
                return;
            }
            if dress(g, &me, &self.worn) {
                viper::log!(
                    "vr clothes: off: {} items of clothing going back on",
                    self.worn.len()
                );
                self.off = false;
            }
        } else if DRESSING.load(Ordering::Relaxed) == 3 && !self.worn.is_empty() {
            // The last dressing failed: again.
            dress(g, &me, &self.worn);
        }
    }

    /// The mod is going (VR off for good, or unloading): the clothes go back on if the game still
    /// runs its timers; the store keeps them for the next start otherwise.
    pub fn end(&mut self, g: &Game<'_>) {
        if !self.off {
            return;
        }
        if let Some(p) = self.ped.and_then(|h| g.ped_from_handle(h)) {
            if dress(g, &p, &self.worn) {
                self.off = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outfit_reads_back_as_written() {
        let items = [
            Item {
                hash: 0xDEAD_BEEF,
                variant: 0,
            },
            Item {
                hash: 7,
                variant: 12,
            },
        ];
        assert_eq!(write(&items), "deadbeef:0,00000007:12");
        assert_eq!(read(&write(&items)).unwrap(), items);
        assert!(read("").is_none());
        assert!(read("zz:1").is_none());
        assert!(read("12").is_none());
    }

    #[test]
    fn what_stays_on_is_not_a_new_dressing() {
        let stays = [Item {
            hash: 1,
            variant: 0,
        }];
        assert_eq!(put_on_since(&stays, &stays), 0);
        assert_eq!(put_on_since(&[], &stays), 0);
        let dressed = [
            Item {
                hash: 1,
                variant: 0,
            },
            Item {
                hash: 2,
                variant: 3,
            },
        ];
        assert_eq!(put_on_since(&dressed, &stays), 1);
    }
}
