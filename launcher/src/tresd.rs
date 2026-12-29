//! The chosen 3D: written to the mod's settings (`vivr_host.toml` and `vivr.toml`) before playing.

use std::path::Path;

use crate::archivos;

/// A key and the other names it may be written with.
type Clave = &'static [&'static str];

const DEL_HOST: [Clave; 3] = [
    &["stereo_alternate", "ojos_alternos"],
    &["stereo_alternate_pure", "ojos_alternos_puros"],
    &["puredark", "afw"],
];
const DEL_MOD: [Clave; 2] = [&["alternate_eyes"], &["synced_eyes"]];

fn cambiar(
    archivo: &Path,
    seccion: Option<&str>,
    valores: &[(Clave, bool)],
) -> std::io::Result<()> {
    // Without the file the mod uses its defaults: it is created with these keys only.
    let antes = archivos::texto_de(archivo)?;
    let despues = valores.iter().fold(antes.clone(), |t, (k, v)| {
        archivos::poner(&t, seccion, k, if *v { "true" } else { "false" })
    });
    if despues == antes {
        return Ok(());
    }
    archivos::copia(archivo)?;
    archivos::guardar(archivo, &despues)
}

/// Sets the mod to alternate eyes or to normal 3D (one picture and its depth).
pub fn aplicar(mods: &Path, alternos: bool) -> std::io::Result<()> {
    let puredark = alternos && mods.join(crate::estado::PUREDARK).is_file();
    cambiar(
        &mods.join("vivr_host.toml"),
        None,
        &[
            (DEL_HOST[0], alternos),
            (DEL_HOST[1], alternos),
            (DEL_HOST[2], puredark),
        ],
    )?;
    cambiar(
        &mods.join("vivr.toml"),
        Some("mod"),
        &[(DEL_MOD[0], alternos), (DEL_MOD[1], alternos)],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_cambia_su_linea() {
        let t = "# puredark = no\r\nstereo = true\r\nojos_alternos_puros = true  # si\r\npuredark_near = 0.75\r\n";
        let r = archivos::poner(t, None, DEL_HOST[1], "false");
        assert_eq!(r, "# puredark = no\r\nstereo = true\r\nojos_alternos_puros = false  # si\r\npuredark_near = 0.75\r\n");
        assert_eq!(
            archivos::poner(t, None, DEL_HOST[2], "true"),
            format!("{t}puredark = true\r\n")
        );
    }

    #[test]
    fn ida_y_vuelta() {
        let d = std::env::temp_dir().join(format!("gta6vr-3d-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("vivr_host.toml"),
            "stereo = true\nstereo_alternate = false\n",
        )
        .unwrap();
        let lee = |f: &str| std::fs::read_to_string(d.join(f)).unwrap();
        aplicar(&d, true).unwrap();
        // Without PureDark's add-on it is not asked for.
        assert_eq!(lee("vivr_host.toml"), "stereo = true\nstereo_alternate = true\nstereo_alternate_pure = true\npuredark = false\n");
        assert_eq!(
            lee("vivr.toml"),
            "[mod]\nalternate_eyes = true\nsynced_eyes = true\n"
        );
        std::fs::write(d.join(crate::estado::PUREDARK), b"x").unwrap();
        aplicar(&d, true).unwrap();
        assert!(lee("vivr_host.toml").contains("puredark = true"));
        aplicar(&d, false).unwrap();
        assert!(
            !lee("vivr_host.toml").contains("alternate = true")
                && lee("vivr_host.toml").contains("puredark = false")
        );
        assert_eq!(
            lee("vivr.toml"),
            "[mod]\nalternate_eyes = false\nsynced_eyes = false\n"
        );
        std::fs::remove_dir_all(&d).unwrap();
    }
}
