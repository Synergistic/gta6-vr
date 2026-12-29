//! The mod's settings files (`key = value` lines, `#` comments): one value read or changed at a time, and
//! everything else, comments included, left as it is.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The key and the value (without comment or quotes) of a line that sets one.
fn clave_y_valor(linea: &str) -> Option<(&str, &str)> {
    let limpia = linea.trim_start_matches('\u{feff}').trim();
    if limpia.starts_with(['#', '[']) {
        return None;
    }
    let (k, v) = limpia.split_once('=')?;
    let v = v.split('#').next().unwrap_or("").trim();
    Some((k.trim(), v.trim_matches('"').trim()))
}

/// The section a `[name]` line opens.
fn seccion_de(linea: &str) -> Option<&str> {
    let l = linea.trim_start_matches('\u{feff}').trim();
    Some(l.strip_prefix('[')?.split_once(']')?.0.trim())
}

/// Whether a line with a key is in the section asked for (`None`: the file has no sections).
fn dentro(actual: &str, pedida: Option<&str>) -> bool {
    pedida.is_none_or(|s| s.eq_ignore_ascii_case(actual))
}

fn es_una(k: &str, claves: &[&str]) -> bool {
    claves.iter().any(|c| c.eq_ignore_ascii_case(k))
}

/// The value the file gives to a key (or to one of its other names): the last one, as the mod reads it.
pub fn leer<'a>(texto: &'a str, seccion: Option<&str>, claves: &[&str]) -> Option<&'a str> {
    let mut actual = "";
    let mut hallado = None;
    for l in texto.lines() {
        if let Some(s) = seccion_de(l) {
            actual = s;
        } else if let Some((k, v)) = clave_y_valor(l) {
            if dentro(actual, seccion) && es_una(k, claves) {
                hallado = Some(v);
            }
        }
    }
    hallado
}

/// As the files write a value: numbers and true/false bare, other words in quotes.
fn escrito(palabra: &str) -> String {
    if palabra == "true" || palabra == "false" || palabra.parse::<f32>().is_ok() {
        palabra.into()
    } else {
        format!("\"{palabra}\"")
    }
}

/// `texto` with the key (`claves[0]`, or the name the file uses) set to `palabra`. If the file does not have
/// it, it goes at the end of its section, which is added too if missing.
pub fn poner(texto: &str, seccion: Option<&str>, claves: &[&str], palabra: &str) -> String {
    let nl = if texto.contains("\r\n") { "\r\n" } else { "\n" };
    let valor = escrito(palabra);
    let mut lineas: Vec<String> = Vec::new();
    let (mut actual, mut puesta, mut fin) = (String::new(), false, None);
    for l in texto.lines() {
        if let Some(s) = seccion_de(l) {
            actual = s.to_string();
        }
        let aqui = dentro(&actual, seccion);
        match clave_y_valor(l) {
            Some((k, _)) if aqui && es_una(k, claves) => {
                puesta = true;
                let (antes, despues) = l.split_once('=').unwrap_or((l, ""));
                let nota = despues
                    .find('#')
                    .map_or(String::new(), |i| format!("  {}", &despues[i..]));
                lineas.push(format!("{antes}= {valor}{nota}"));
            }
            _ => lineas.push(l.to_string()),
        }
        if aqui && !l.trim().is_empty() {
            fin = Some(lineas.len());
        }
    }
    if !puesta {
        let nueva = format!("{} = {valor}", claves[0]);
        match (fin, seccion) {
            (Some(i), Some(_)) => lineas.insert(i, nueva),
            (None, Some(s)) => lineas.extend([format!("[{s}]"), nueva]),
            (_, None) => lineas.push(nueva),
        }
    }
    lineas.join(nl) + nl
}

/// The file's text; empty if there is no file.
pub fn texto_de(archivo: &Path) -> io::Result<String> {
    match std::fs::read_to_string(archivo) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
}

/// Writes the file through another one beside it, so that a cut never leaves it half written and the mod
/// never reads half of it.
pub fn guardar(archivo: &Path, texto: &str) -> io::Result<()> {
    let mut nombre = archivo.as_os_str().to_owned();
    nombre.push(".nuevo");
    let nuevo = PathBuf::from(nombre);
    let r = (|| {
        let mut f = std::fs::File::create(&nuevo)?;
        f.write_all(texto.as_bytes())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&nuevo, archivo)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&nuevo);
    }
    r
}

/// Keeps the file as it was before the launcher first changed it (`.antes-launcher`).
pub fn copia(archivo: &Path) -> io::Result<()> {
    let mut nombre = archivo.as_os_str().to_owned();
    nombre.push(".antes-launcher");
    let copia = PathBuf::from(nombre);
    if archivo.is_file() && !copia.exists() {
        std::fs::copy(archivo, copia)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: Option<&str> = Some("mod");

    #[test]
    fn se_lee_como_lo_lee_el_mod() {
        let t = "\u{feff}vibration = 0.5 # half\r\n# vibration = 1\r\nVIBRATION = \"0.8\"\r\n";
        assert_eq!(leer(t, None, &["vibration"]), Some("0.8"));
        assert_eq!(leer(t, None, &["dead_zone"]), None);
        let t = "sharp = true\n[keys]\nsharp = 1\n[mod]\nsharp = \"false\"\n[mod.ui]\nsharp = 2\n";
        assert_eq!(leer(t, M, &["sharp"]), Some("false"));
        assert_eq!(
            leer("panel_hud = no", None, &["ui_panel", "panel_hud"]),
            Some("no")
        );
    }

    #[test]
    fn solo_cambia_su_linea() {
        let t = "# a = 1\r\n[mod]\r\na = 1  # one\r\nb = 2\r\n\r\n[keys]\r\na = K\r\n";
        assert_eq!(
            poner(t, M, &["a"], "2.5"),
            "# a = 1\r\n[mod]\r\na = 2.5  # one\r\nb = 2\r\n\r\n[keys]\r\na = K\r\n"
        );
        // A new one goes in its section, not at the end of the file.
        assert_eq!(
            poner(t, M, &["c"], "half"),
            "# a = 1\r\n[mod]\r\na = 1  # one\r\nb = 2\r\nc = \"half\"\r\n\r\n[keys]\r\na = K\r\n"
        );
    }

    #[test]
    fn sin_archivo_o_sin_seccion() {
        assert_eq!(poner("", M, &["a"], "true"), "[mod]\na = true\n");
        assert_eq!(poner("", None, &["a"], "true"), "a = true\n");
        assert_eq!(
            poner("[keys]\nx = Y\n", M, &["a"], "1"),
            "[keys]\nx = Y\n[mod]\na = 1\n"
        );
    }
}
