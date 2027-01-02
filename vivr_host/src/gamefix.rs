//! Changes to single instructions of the game, in memory, each behind a setting of its own in
//! `vivr_host.toml` (all off as delivered). Called by the loader when the game's executable has
//! just been loaded, before any of its code runs; the file on the disk is never changed.
//!
//! Each change compares all the bytes it expects at all its places first. If one differs (another
//! build, or another mod was there first) nothing of it is written and one log line says so.
//!
//! The addresses are RVAs of game 1.0.2.1. Where each comes from is said beside it; on
//! 1 January 2027 the bytes were compared with the game's executable and all were as written here.

use std::ffi::c_void;

use windows::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows::Win32::System::Memory::{
    VirtualProtect, PAGE_EXECUTE_READWRITE, PAGE_PROTECTION_FLAGS,
};
use windows::Win32::System::Threading::GetCurrentProcess;

use crate::config::Config;
use crate::log;

/// One place: the bytes that must be there, and the ones written over the first of them.
struct Site {
    rva: usize,
    old: &'static [u8],
    new: &'static [u8],
}

struct Fix {
    /// The setting that asks for it.
    setting: &'static str,
    /// What it does, for the log.
    does: &'static str,
    sites: &'static [Site],
}

/// `game_masks`: the game draws, for its own upscaler, two small pictures that say where the last
/// pictures are not to be trusted (glass, particles, smoke). It asks a byte of its upscaler's object
/// (+98h) whether to, and nothing ever sets that byte to 1: the object's constructor (+0x56D9C20)
/// clears it. The three questions `cmp byte ptr [reg+98h], 1` become `..., 0`.
///
/// Vodka Continued 1.1.5 hands them to DLSS as `DLSS.Input.Bias.Current.Color.Mask`, also with Ray
/// Reconstruction: there it joins the two (the larger of both, `LARP_DLSS_MASK_COMBINE`), and its own
/// mask of lone bright points is then not used (`dlss/bias_mask.rs` and `scene` in `rr/convert.rs`).
///
/// From PengVIn 8193d6cd (`FSR_MASKS`), through pull request 681 of Vodka Continued
/// (GPL-3.0-or-later); see THIRD_PARTY.md.
const GAME_MASKS: Fix = Fix {
    setting: "game_masks",
    does: "the game draws its own masks for glass and particles and gives them to DLSS",
    sites: &[
        // Whether the two pictures are made; the object is in rsi.
        Site {
            rva: 0x28F_094E,
            old: &[0x80, 0xBE, 0x98, 0, 0, 0, 1],
            new: &[0x80, 0xBE, 0x98, 0, 0, 0, 0],
        },
        // Whether they are drawn in each frame; the object is in rdi.
        Site {
            rva: 0x28E_F77F,
            old: &[0x80, 0xBF, 0x98, 0, 0, 0, 1],
            new: &[0x80, 0xBF, 0x98, 0, 0, 0, 0],
        },
        // Whether they are handed to the upscaler's dispatch; the object is in rdi.
        Site {
            rva: 0x28F_003C,
            old: &[0x80, 0xBF, 0x98, 0, 0, 0, 1],
            new: &[0x80, 0xBF, 0x98, 0, 0, 0, 0],
        },
    ],
};

/// `hair_sun_shadow`: with the game's ray-traced local shadows at Low, no box of hair (type 4) is
/// made for the sun's shadows, and hair with the sun behind or beside it glows through its whole
/// volume. The box is made when bit 28 of the hair's draw flags is set; here the game puts that bit
/// together from three bytes of its start-up. The first 15 bytes become `mov eax, [rbp-10h]; mov ecx,
/// 10000000h; jmp +0x3B10CD; nop`: the bit is always set, and the jump goes where the old code's own
/// last jump goes. The three bytes stay, so the shadows of local lights are as they were.
///
/// From larp-more-better (`apps/larp/src/hair.rs`), through pull request 4595 of Vodka
/// (GPL-3.0-or-later); see THIRD_PARTY.md.
const HAIR_SUN_SHADOW: Fix = Fix {
    setting: "hair_sun_shadow",
    does: "hair always gets the sun's shadow (no glow with the sun behind it)",
    sites: &[
        // Where bit 28 of the hair's draw flags is put together. The displacements in the old bytes
        // are relative to the code: the same wherever the game is loaded.
        Site {
            rva: 0x3B_10A5,
            old: &[
                0x80, 0x3D, 0x34, 0x9A, 0x9C, 0x08, 0x00, 0x74, 0x1A, 0x8A, 0x0D, 0x75, 0x8B, 0x9A,
                0x08, 0x0A, 0x0D, 0x6E, 0x8B, 0x9A, 0x08, 0x8B, 0x45, 0xF0, 0x0F, 0xB6, 0xC9, 0x83,
                0xE1, 0x01, 0xC1, 0xE1, 0x1C, 0xEB, 0x05,
            ],
            new: &[
                0x8B, 0x45, 0xF0, 0xB9, 0x00, 0x00, 0x00, 0x10, 0xEB, 0x1E, 0x0F, 0x1F, 0x44, 0x00,
                0x00,
            ],
        },
    ],
};

/// The changes the settings ask for.
fn wanted(c: &Config) -> impl Iterator<Item = &'static Fix> {
    [
        (c.game_masks, &GAME_MASKS),
        (c.hair_sun_shadow, &HAIR_SUN_SHADOW),
    ]
    .into_iter()
    .filter_map(|(on, fix)| on.then_some(fix))
}

/// The game 1.0.2.1 is mapped at `base`, `size` bytes, and none of its code has run yet.
pub(crate) fn game_mapped(base: usize, size: usize, c: &Config) {
    let mut made = 0;
    for fix in wanted(c) {
        // SAFETY: the whole image is mapped, and nothing runs in it yet.
        match unsafe { apply(fix, base, size, write_code) } {
            Ok(()) => {
                made += 1;
                log!(
                    "game change {}: made ({} place(s)): {}",
                    fix.setting,
                    fix.sites.len(),
                    fix.does
                );
            }
            Err(why) => log!("game change {}: NOT made: {why}", fix.setting),
        }
    }
    if made > 1 {
        log!("game change: {made} are on together: what is seen in this run cannot be put down to one of them");
    }
}

/// Makes all of `fix`, or nothing of it.
///
/// # Safety
/// `size` bytes at `base` can be read, and nothing else writes or runs them during the call.
unsafe fn apply(
    fix: &Fix,
    base: usize,
    size: usize,
    mut write: impl FnMut(usize, &[u8]) -> bool,
) -> Result<(), String> {
    for s in fix.sites {
        if s.new.len() > s.old.len() || s.rva.checked_add(s.old.len()).is_none_or(|end| end > size)
        {
            return Err(format!("+{:#x} is not inside the game", s.rva));
        }
        // SAFETY: inside the image, checked just now.
        let there = unsafe { std::slice::from_raw_parts((base + s.rva) as *const u8, s.old.len()) };
        if there != s.old {
            return Err(format!(
                "other bytes than expected at +{:#x} ({there:02x?}); nothing was changed",
                s.rva
            ));
        }
    }
    for (i, s) in fix.sites.iter().enumerate() {
        if write(base + s.rva, s.new) {
            continue;
        }
        // Half a change is worse than none: the places done before it get their bytes back.
        let back = fix.sites[..i]
            .iter()
            .all(|d| write(base + d.rva, &d.old[..d.new.len()]));
        return Err(format!(
            "+{:#x} could not be written; {}",
            s.rva,
            if back {
                "nothing stays changed"
            } else {
                "and a place before it COULD NOT be put back: turn the setting off and start again"
            }
        ));
    }
    Ok(())
}

/// Writes code of the game and gives the page its protection back. False: nothing was written.
fn write_code(at: usize, bytes: &[u8]) -> bool {
    let mut old = PAGE_PROTECTION_FLAGS(0);
    // SAFETY: bytes of the game's mapped image (`apply` compared them), which runs nothing yet.
    unsafe {
        if VirtualProtect(
            at as *const c_void,
            bytes.len(),
            PAGE_EXECUTE_READWRITE,
            &mut old,
        )
        .is_err()
        {
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
        let mut was = PAGE_PROTECTION_FLAGS(0);
        let _ = VirtualProtect(at as *const c_void, bytes.len(), old, &mut was);
        let _ = FlushInstructionCache(GetCurrentProcess(), Some(at as *const c_void), bytes.len());
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse;

    const ALL: [&Fix; 2] = [&GAME_MASKS, &HAIR_SUN_SHADOW];

    /// A picture of the game: only the places of `fix`, at their distance from the lowest one.
    fn image(fix: &Fix) -> (Vec<u8>, usize, usize) {
        let low = fix.sites.iter().map(|s| s.rva).min().unwrap();
        let end = fix.sites.iter().map(|s| s.rva + s.old.len()).max().unwrap();
        let mut bytes = vec![0xCC; end - low];
        for s in fix.sites {
            bytes[s.rva - low..][..s.old.len()].copy_from_slice(s.old);
        }
        // The base that puts the lowest place at the first byte.
        let base = (bytes.as_ptr() as usize).wrapping_sub(low);
        (bytes, base, end)
    }

    fn poke(at: usize, bytes: &[u8]) -> bool {
        // SAFETY: inside the test's own picture.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) };
        true
    }

    #[test]
    fn nothing_is_changed_unless_it_is_asked_for() {
        assert_eq!(wanted(&parse("").0).count(), 0);
        for (text, setting) in [
            ("game_masks = true", "game_masks"),
            ("hair_sun_shadow = true", "hair_sun_shadow"),
        ] {
            let (c, _, bad) = parse(text);
            let on: Vec<_> = wanted(&c).map(|f| f.setting).collect();
            assert_eq!((on, bad.len()), (vec![setting], 0));
        }
        assert_eq!(parse("game_masks = perhaps").2.len(), 1);
    }

    #[test]
    fn a_change_is_made_where_the_bytes_are_right() {
        for fix in ALL {
            let (bytes, base, end) = image(fix);
            let before = bytes.clone();
            unsafe { apply(fix, base, end, poke) }.unwrap();
            let low = fix.sites.iter().map(|s| s.rva).min().unwrap();
            let mut expected = before;
            for s in fix.sites {
                expected[s.rva - low..][..s.new.len()].copy_from_slice(s.new);
            }
            assert!(bytes == expected, "{}", fix.setting);
            // A second time the bytes are others: nothing is written.
            assert!(unsafe { apply(fix, base, end, |_, _| panic!("written")) }.is_err());
        }
    }

    /// One other byte anywhere, at any place: nothing of the change is written.
    #[test]
    fn other_bytes_are_left_alone() {
        for fix in ALL {
            let low = fix.sites.iter().map(|s| s.rva).min().unwrap();
            for s in fix.sites {
                for i in 0..s.old.len() {
                    let (mut bytes, base, end) = image(fix);
                    bytes[s.rva - low + i] ^= 0x40;
                    let said = unsafe { apply(fix, base, end, |_, _| panic!("written")) };
                    assert!(said.unwrap_err().contains("other bytes"));
                }
            }
            let (_bytes, base, end) = image(fix);
            assert!(unsafe { apply(fix, base, end - 1, |_, _| panic!("written")) }.is_err());
        }
    }

    #[test]
    fn a_change_that_fails_half_way_is_taken_back() {
        for fails_at in 0..GAME_MASKS.sites.len() {
            let (bytes, base, end) = image(&GAME_MASKS);
            let before = bytes.clone();
            let mut writes = 0;
            let said = unsafe {
                apply(&GAME_MASKS, base, end, |at, b| {
                    writes += 1;
                    writes != fails_at + 1 && poke(at, b)
                })
            };
            assert!(said.unwrap_err().contains("nothing stays changed"));
            assert!(bytes == before && writes == 2 * fails_at + 1);
        }
    }

    #[test]
    fn the_masks_are_asked_for_with_nought_and_nothing_else_differs() {
        for s in GAME_MASKS.sites {
            assert_eq!((s.old[..6].to_vec(), s.old[6]), (s.new[..6].to_vec(), 1));
            assert_eq!(s.new[6], 0);
        }
    }

    /// The new jump goes to where the old code's last jump went.
    #[test]
    fn the_hair_goes_on_at_the_same_place() {
        let s = &HAIR_SUN_SHADOW.sites[0];
        assert_eq!((s.new[8], s.old[33]), (0xEB, 0xEB));
        let (new, old) = (
            s.rva + 10 + usize::from(s.new[9]),
            s.rva + 35 + usize::from(s.old[34]),
        );
        assert_eq!((new, old), (0x3B_10CD, 0x3B_10CD));
        // mov ecx, 1 << 28
        assert_eq!(s.new[3], 0xB9);
        assert_eq!(u32::from_le_bytes(s.new[4..8].try_into().unwrap()), 1 << 28);
    }

    /// The real write, on a page that can be read and run, and not written.
    #[test]
    fn code_is_written_and_its_page_stays_closed() {
        use windows::Win32::System::Memory::*;
        unsafe {
            let page = VirtualAlloc(None, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READ);
            assert!(!page.is_null());
            assert!(write_code(page as usize + 16, &[1, 2, 3]));
            assert_eq!(
                std::slice::from_raw_parts((page as *const u8).add(15), 5),
                &[0, 1, 2, 3, 0]
            );
            let mut info = MEMORY_BASIC_INFORMATION::default();
            VirtualQuery(Some(page), &mut info, size_of_val(&info));
            assert_eq!(info.Protect, PAGE_EXECUTE_READ);
            VirtualFree(page, 0, MEM_RELEASE).unwrap();
            // An address with no memory behind it: said, and nothing written.
            let none = VirtualAlloc(None, 4096, MEM_RESERVE, PAGE_NOACCESS);
            assert!(!none.is_null() && !write_code(none as usize + 16, &[1]));
            VirtualFree(none, 0, MEM_RELEASE).unwrap();
        }
    }
}
