//! The settings pages of the window: fills them from the files and writes what the person changes.

use std::path::Path;
use std::rc::Rc;

use slint::{Model, ModelRc, SharedString, VecModel};

use crate::idioma::t;
use crate::opciones::{todas, Archivos, Deshacer, Opcion, Tipo, PAGINAS};
use crate::{Renglon, Ventana};

#[derive(Default)]
pub struct Paginas {
    archivos: Archivos,
    renglones: Rc<VecModel<Renglon>>,
    /// The last change, and the setting if it was only one.
    deshacer: Option<(Option<&'static str>, Deshacer)>,
    /// A game is open: what is read only at its start cannot be changed.
    abierto: bool,
}

fn opcion(id: i32) -> Option<&'static Opcion> {
    todas().nth(usize::try_from(id).ok()?).map(|x| x.2)
}

fn textos(l: impl Iterator<Item = &'static str>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        l.map(SharedString::from).collect::<Vec<_>>(),
    ))
}

/// Whether the window is on a settings page (or on a search, which looks like one).
pub fn a_la_vista(v: &Ventana) -> bool {
    v.get_pagina() != 0 || !v.get_buscado().trim().is_empty()
}

impl Paginas {
    pub fn preparar(&self, v: &Ventana) {
        v.set_paginas(textos(PAGINAS.iter().map(|p| t(p.nombre.0, p.nombre.1))));
        v.set_renglones(self.renglones.clone().into());
        v.on_leer(|id, x| {
            opcion(id)
                .map(|o| o.lectura(o.ajustar(x)).into())
                .unwrap_or_default()
        });
    }

    /// Reads the files again and shows the page. `juego`: the game's folder, if it is known.
    pub fn abrir(
        &mut self,
        v: &Ventana,
        mods: &Path,
        juego: Option<&Path>,
        alternos: bool,
        abierto: bool,
    ) {
        self.archivos = Archivos::abrir(mods, juego);
        if abierto && !self.abierto {
            // The game has already read its settings: undoing now would do nothing in it.
            self.deshacer = None;
            v.set_se_deshace(false);
        }
        self.abierto = abierto;
        self.pintar(v, alternos);
    }

    /// Whether what is shown is out of date: the files or whether there is a game open have changed.
    pub fn vieja(&self, abierto: bool) -> bool {
        self.abierto != abierto || self.archivos.viejos()
    }

    fn bloqueada(&self, o: &Opcion) -> bool {
        (self.abierto && o.al_abrir) || !self.archivos.se_puede(o)
    }

    /// The settings on show, with their numbers.
    fn visibles(
        &self,
        v: &Ventana,
        alternos: bool,
    ) -> Vec<(i32, &'static str, &'static str, &'static Opcion)> {
        let buscado = v.get_buscado();
        let buscado = buscado.trim();
        let pagina = v.get_pagina() as usize;
        todas()
            .enumerate()
            .filter(|(_, (p, _, o))| {
                o.sirve(alternos)
                    && if buscado.is_empty() {
                        p + 1 == pagina
                    } else {
                        o.coincide(buscado)
                    }
            })
            .map(|(id, (p, g, o))| {
                let p = &PAGINAS[p];
                (
                    id as i32,
                    t(p.nombre.0, p.nombre.1),
                    t(g.nombre.0, g.nombre.1),
                    o,
                )
            })
            .collect()
    }

    fn renglon(&self, id: i32, o: &'static Opcion) -> Renglon {
        let valor = self.archivos.valor(o);
        let mut r = Renglon {
            id,
            nombre: t(o.nombre.0, o.nombre.1).into(),
            texto: t(o.texto.0, o.texto.1).into(),
            valor,
            lectura: o.lectura(valor).into(),
            elegida: o.elegida(valor) as i32,
            cambiado: o.cambiada(valor),
            bloqueado: self.bloqueada(o),
            ..Renglon::default()
        };
        match o.tipo {
            Tipo::SiNo(..) => r.tipo = 1,
            Tipo::Numero(min, max, paso, ..) => {
                (r.tipo, r.minimo, r.maximo, r.paso) = (2, min, max, paso);
            }
            Tipo::Lista(l) => {
                r.tipo = 3;
                r.opciones = textos(l.iter().map(|x| t(x.0 .0, x.0 .1)));
            }
        }
        r
    }

    pub fn pintar(&mut self, v: &Ventana, alternos: bool) {
        if !a_la_vista(v) {
            return;
        }
        let buscando = !v.get_buscado().trim().is_empty();
        let visibles = self.visibles(v, alternos);
        let mut filas: Vec<Renglon> = Vec::new();
        let mut titulo_de_antes = String::new();
        for (id, pagina, grupo, o) in &visibles {
            let titulo = if buscando {
                format!(
                    "{pagina}: {}",
                    grupo
                        .to_lowercase()
                        .replace("vr", "VR")
                        .replace("3d", "3D")
                        .replace("hud", "HUD")
                )
            } else {
                grupo.to_string()
            };
            let mut r = self.renglon(*id, o);
            if titulo != titulo_de_antes {
                if let Some(u) = filas.last_mut() {
                    u.ultimo = true;
                }
                filas.push(Renglon {
                    id: -1,
                    nombre: titulo.clone().into(),
                    ..Renglon::default()
                });
                titulo_de_antes = titulo;
                r.primero = true;
            }
            filas.push(r);
        }
        if let Some(u) = filas.last_mut() {
            u.ultimo = true;
        }

        let hay_cambios = !buscando && filas.iter().any(|r| r.cambiado && !r.bloqueado);
        let bloqueadas = filas.iter().any(|r| r.bloqueado);
        // The same rows: only what has changed in them, so that the page does not jump.
        let iguales = filas.len() == self.renglones.row_count()
            && self
                .renglones
                .iter()
                .zip(&filas)
                .all(|(a, b)| a.id == b.id && a.tipo == b.tipo);
        if iguales {
            for (i, mut r) in filas.into_iter().enumerate() {
                let Some(vieja) = self.renglones.row_data(i) else {
                    continue;
                };
                r.opciones = vieja.opciones.clone();
                if r != vieja {
                    self.renglones.set_row_data(i, r);
                }
            }
        } else {
            self.renglones.set_vec(filas);
        }

        v.set_hay_cambios(hay_cambios);
        if buscando {
            v.set_titulo(t("Buscar", "Search").into());
            v.set_texto(match visibles.len() {
                0 => t(
                    "Ningún ajuste con esas palabras. Prueba con otra, por ejemplo «radar» o «giro».",
                    "No setting has those words. Try another, such as \"radar\" or \"turn\".",
                )
                .into(),
                1 => t("1 ajuste", "1 setting").into(),
                n => format!("{n} {}", t("ajustes", "settings")).into(),
            });
        } else if let Some(p) = PAGINAS.get(v.get_pagina() as usize - 1) {
            v.set_titulo(t(p.nombre.0, p.nombre.1).into());
            v.set_texto(t(p.texto.0, p.texto.1).into());
        }
        let sin_juego = visibles.iter().any(|x| !self.archivos.se_puede(x.3));
        v.set_aviso(if sin_juego {
            t(
                "Para cambiar los ajustes apagados, elige antes la carpeta del juego en «Jugar».",
                "To change the greyed settings, pick the game's folder in \"Play\" first.",
            )
        } else if self.abierto && bloqueadas {
            t(
                "El juego está abierto. Lo que puedes tocar aquí cambia al momento en las gafas; lo apagado, desde el menú VR del juego (hunde las dos palancas) o al cerrarlo.",
                "The game is open. What you can touch here changes in the headset at once; the greyed ones, in the game's VR menu (hold both sticks in) or once it is closed.",
            )
        } else {
            ""
        }
        .into());
    }

    fn escribir(&mut self, v: &Ventana, valores: &[(&Opcion, f32)]) -> bool {
        v.set_se_deshace(false);
        let cual = match valores {
            [(o, _)] => Some(o.clave()),
            _ => None,
        };
        let anterior = self.deshacer.take();
        match self.archivos.poner(valores) {
            Ok(d) => {
                let d = match anterior {
                    Some((c, a)) if c.is_some() && c == cual => a.y(d),
                    _ => d,
                };
                self.deshacer = Some((cual, d));
                v.set_se_deshace(true);
                v.set_mensaje(
                    if self.abierto {
                        t(
                            "Guardado. Ya se nota en las gafas.",
                            "Saved. The headset has it already.",
                        )
                    } else {
                        t("Guardado.", "Saved.")
                    }
                    .into(),
                );
                true
            }
            Err(e) => {
                v.set_mensaje(
                    format!(
                        "{} {e}",
                        t(
                            "No he podido guardar el ajuste:",
                            "Could not save the setting:"
                        )
                    )
                    .into(),
                );
                false
            }
        }
    }

    /// `x`: the value or, in a list, which one.
    pub fn cambiar(&mut self, v: &Ventana, id: i32, x: f32, alternos: bool) {
        let Some(o) = opcion(id).filter(|o| !self.bloqueada(o)) else {
            return;
        };
        let valor = match o.tipo {
            Tipo::Lista(l) => l[(x.max(0.0) as usize).min(l.len() - 1)].1,
            _ => o.ajustar(x),
        };
        self.escribir(v, &[(o, valor)]);
        self.pintar(v, alternos);
    }

    pub fn reponer(&mut self, v: &Ventana, id: i32, alternos: bool) {
        if let Some(o) = opcion(id).filter(|o| !self.bloqueada(o)) {
            self.escribir(v, &[(o, o.fabrica)]);
            self.pintar(v, alternos);
        }
    }

    /// Resets the page on show or everything. It can be undone.
    pub fn reponer_varios(&mut self, v: &Ventana, todo: bool, alternos: bool) {
        let cuales: Vec<&'static Opcion> = if todo {
            todas().map(|x| x.2).collect()
        } else {
            self.visibles(v, alternos)
                .into_iter()
                .map(|x| x.3)
                .collect()
        };
        let valores: Vec<(&Opcion, f32)> = cuales
            .into_iter()
            .filter(|o| !self.bloqueada(o) && o.cambiada(self.archivos.valor(o)))
            .map(|o| (o, o.fabrica))
            .collect();
        if valores.is_empty() {
            v.set_se_deshace(false);
            v.set_mensaje(
                t(
                    "Ya está todo como viene el mod.",
                    "Everything is already as the mod comes.",
                )
                .into(),
            );
            return;
        }
        if self.escribir(v, &valores) {
            v.set_mensaje(
                match valores.len() {
                    1 => t("1 ajuste restablecido.", "1 setting reset.").to_string(),
                    n => format!("{n} {}", t("ajustes restablecidos.", "settings reset.")),
                }
                .into(),
            );
        }
        self.pintar(v, alternos);
    }

    pub fn deshacer(&mut self, v: &Ventana, alternos: bool) {
        v.set_se_deshace(false);
        let Some((_, d)) = self.deshacer.take() else {
            return;
        };
        v.set_mensaje(match self.archivos.deshacer(d) {
            Ok(()) => t("Deshecho.", "Undone.").into(),
            Err(e) => format!(
                "{} {e}",
                t("No he podido deshacerlo:", "Could not undo it:")
            )
            .into(),
        });
        self.pintar(v, alternos);
    }
}
