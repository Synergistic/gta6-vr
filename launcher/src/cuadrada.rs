//! The nearly square picture ("cuadrada"): as many pixels as 4K, shared out as the headset needs them.
//!
//! Each eye sees about as much up and down as to the sides. A 16:9 picture shown that way has half as many
//! pixels again to the side as up and down, and what is fewest is what looks soft. The engine only takes a
//! handful of sizes in `LARP_RESOLUTION`; any other goes in its own `ultrawide\uw-options.ini`, which it reads
//! once, when the game starts (VI-Ultrawide, built into VODKA since 0.4.13). That file may have the player's own
//! options for playing on the monitor, so it is put aside for the start and back as soon as the engine's log
//! says that it has been read, or when the game has closed. If the launcher or the PC stops in between, the
//! next run of the launcher puts it back: ours is known by its first line. If the game restarts itself later on,
//! the new one reads the player's own file again.

use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

/// 3840x2160 has 8.29 million pixels, this 8.26. Both sides are whole numbers of the engine's 128-pixel tiles.
pub const TAMANO: (u32, u32) = (3072, 2688);

/// What the engine is told besides the file.
pub const ENTORNO: &[(&str, &str)] = &[
    ("LARP_ULTRAWIDE", "1"),
    // The window of another size is not remembered for the game without the headset.
    ("LARP_WINDOW_MEMORY", "0"),
];
/// It wins over the file, so it must not be there.
pub const SIN: &str = "LARP_RESOLUTION";

const MARCA: &str =
    "// GTA6-VR: for one VR session; changes made here are lost. Your own file is beside this one and comes back.";

fn archivo(motor: &Path) -> PathBuf {
    motor.join("ultrawide").join("uw-options.ini")
}

fn apartado(motor: &Path) -> PathBuf {
    motor.join("ultrawide").join("uw-options.ini.antes-gta6vr")
}

/// The engine adds the options a file lacks, so all of them are here.
fn texto((ancho, alto): (u32, u32)) -> String {
    format!(
        "{MARCA}\nauto_res = false\nres_x = {ancho}\nres_y = {alto}\nborderless_fullscreen =\nscale_to_fit =\n\
         stretch_to_fit =\nfov_scale =\nhud_scale =\nloading_art = fit\ndisable_upscaling = off\n\
         ignore_gamever = false\n"
    )
}

/// Whether the file there is ours (`false` too if there is none).
fn es_nuestro(archivo: &Path) -> io::Result<bool> {
    match std::fs::read(archivo) {
        Ok(t) => Ok(t.starts_with(MARCA.as_bytes())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Puts our size in the engine's file. `motor`: the folder of the engine's program.
pub fn preparar(motor: &Path) -> io::Result<()> {
    reponer(motor)?;
    let (archivo, apartado) = (archivo(motor), apartado(motor));
    if let Some(carpeta) = archivo.parent() {
        std::fs::create_dir_all(carpeta)?;
    }
    // Written whole under another name first: a power cut never leaves half a file where the engine looks, which
    // would later be taken for the player's.
    let nuevo = archivo.with_extension("ini.gta6vr");
    let mut f = std::fs::File::create(&nuevo)?;
    f.write_all(texto(TAMANO).as_bytes())?;
    f.sync_all()?;
    drop(f);
    match std::fs::rename(&archivo, &apartado) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            let _ = std::fs::remove_file(&nuevo);
            return Err(e);
        }
        _ => {}
    }
    let r = std::fs::rename(&nuevo, &archivo);
    if r.is_err() {
        let _ = std::fs::remove_file(&nuevo);
        let _ = reponer(motor);
    }
    r
}

/// Puts back the player's own file, or none if there was none. Nothing to put back is not an error.
pub fn reponer(motor: &Path) -> io::Result<()> {
    let (archivo, apartado) = (archivo(motor), apartado(motor));
    let nuestro = es_nuestro(&archivo)?;
    if apartado.is_file() {
        if nuestro || !archivo.exists() {
            // (In one step: it takes the place of ours.)
            return std::fs::rename(&apartado, &archivo);
        }
        // Somebody wrote a new one meanwhile: that is the one to keep, and the old one stays under another name.
        let libre = (1..)
            .map(|n| apartado.with_extension(format!("anterior{n}")))
            .find(|p| !p.exists());
        return libre.map_or(Ok(()), |p| std::fs::rename(&apartado, p));
    }
    if nuestro {
        return std::fs::remove_file(&archivo);
    }
    Ok(())
}

/// Whether there is something to put back.
#[cfg_attr(not(test), allow(dead_code))]
pub fn pendiente(motor: &Path) -> bool {
    apartado(motor).is_file() || es_nuestro(&archivo(motor)).unwrap_or(false)
}

/// Whether the engine's log already has the line it writes after reading the file:
/// `Ultrawide on (VI-Ultrawide by outcome): 3072x2688 resolution; options in ...`.
#[cfg_attr(not(test), allow(dead_code))]
fn leido(registro: &str) -> bool {
    registro.lines().any(|l| l.contains("Ultrawide on ("))
}

/// Puts the file back when it no longer matters to the game in `registro`. To be called where `dlss5::vigilar` is. `abierto` is only asked with
/// something to put back.
#[cfg_attr(not(test), allow(dead_code))]
pub fn vigilar(motor: &Path, registro: &Path, abierto: impl FnOnce() -> bool) {
    if !pendiente(motor) {
        return;
    }
    let ya = std::fs::read(registro).is_ok_and(|t| leido(&String::from_utf8_lossy(&t)));
    if ya || !abierto() {
        // If it fails (another program has the file open), the next round tries again.
        let _ = reponer(motor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUYO: &str = "auto_res = true\nhud_scale = 0.8\n";

    fn montar(nombre: &str, suyo: Option<&str>) -> PathBuf {
        let motor =
            std::env::temp_dir().join(format!("gta6vr-cuadrada-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&motor);
        std::fs::create_dir_all(&motor).unwrap();
        if let Some(t) = suyo {
            std::fs::create_dir_all(motor.join("ultrawide")).unwrap();
            std::fs::write(archivo(&motor), t).unwrap();
        }
        motor
    }

    fn lee(motor: &Path) -> Option<String> {
        std::fs::read_to_string(archivo(motor)).ok()
    }

    #[test]
    fn los_pixeles_son_los_de_4k() {
        let (w, h) = TAMANO;
        let parte = f64::from(w * h) / f64::from(3840 * 2160);
        assert!((0.98..=1.0).contains(&parte), "{parte}");
        assert_eq!((w % 128, h % 128), (0, 0));
    }

    #[test]
    fn el_archivo_del_jugador_vuelve() {
        let motor = montar("vuelve", Some(SUYO));
        for _ in 0..2 {
            // (The second time as after a crash: the one put aside is still the player's.)
            preparar(&motor).unwrap();
            let t = lee(&motor).unwrap();
            assert!(
                t.contains("\nres_x = 3072\nres_y = 2688\n") && t.contains("auto_res = false"),
                "{t}"
            );
            assert!(pendiente(&motor));
        }
        reponer(&motor).unwrap();
        assert_eq!(
            (lee(&motor).as_deref(), pendiente(&motor)),
            (Some(SUYO), false)
        );
        reponer(&motor).unwrap();
        assert_eq!(lee(&motor).as_deref(), Some(SUYO));
        std::fs::remove_dir_all(&motor).unwrap();
    }

    #[test]
    fn sin_archivo_no_queda_ninguno() {
        let motor = montar("sin", None);
        reponer(&motor).unwrap();
        preparar(&motor).unwrap();
        assert!(lee(&motor).is_some());
        reponer(&motor).unwrap();
        assert_eq!((lee(&motor), pendiente(&motor)), (None, false));
        std::fs::remove_dir_all(&motor).unwrap();
    }

    #[test]
    fn uno_escrito_durante_la_partida_se_respeta() {
        let motor = montar("nuevo", Some(SUYO));
        for n in 1..=2 {
            // (Twice: what was put aside the first time is not written over.)
            preparar(&motor).unwrap();
            std::fs::write(archivo(&motor), "auto_res = false\n").unwrap();
            reponer(&motor).unwrap();
            assert_eq!(lee(&motor).as_deref(), Some("auto_res = false\n"));
            assert!(!pendiente(&motor));
            assert_eq!(
                std::fs::read_dir(motor.join("ultrawide")).unwrap().count(),
                1 + n
            );
        }
        std::fs::remove_dir_all(&motor).unwrap();
    }

    #[test]
    fn vuelve_al_leerlo_el_motor_o_al_cerrarse() {
        let motor = montar("vigilar", Some(SUYO));
        let registro = motor.join("ultima-partida.log");
        preparar(&motor).unwrap();
        std::fs::write(&registro, "preparing\n").unwrap();
        vigilar(&motor, &registro, || true);
        assert!(pendiente(&motor), "the engine has not read it yet");
        std::fs::write(
            &registro,
            "Ultrawide on (VI-Ultrawide by outcome): 3072x2688 resolution; options in x.\r\n",
        )
        .unwrap();
        vigilar(&motor, &registro, || true);
        assert_eq!(lee(&motor).as_deref(), Some(SUYO));
        // Closed before reading it.
        std::fs::write(&registro, "").unwrap();
        preparar(&motor).unwrap();
        vigilar(&motor, &registro, || false);
        assert_eq!(lee(&motor).as_deref(), Some(SUYO));
        vigilar(&motor, &registro, || panic!("nothing to put back"));
        std::fs::remove_dir_all(&motor).unwrap();
    }
}
