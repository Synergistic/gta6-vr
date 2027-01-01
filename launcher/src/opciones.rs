//! The mod's settings that the launcher shows: which ones, on which page, with what words, and how each is
//! read from and written to its file.
//!
//! To add one: a line in its page's group below. The tests check it against the mod's own source.
//!
//! The headset's settings live in `vivr_host.toml`, which the mod reads again whenever it changes: they
//! apply at once. The game mod's are read when the game starts, from `vivr.toml` and, on top of it, from
//! `<game>\mods\vivr\settings.toml`, where the in-game VR menu saves. The launcher writes there too: a value
//! in `vivr.toml` alone would lose against one saved from the menu.

use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::archivos;
use crate::idioma::{es, t};

/// Spanish and English.
type Texto = (&'static str, &'static str);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Donde {
    /// `vivr_host.toml`.
    Gafas,
    /// The game mod's: `settings.toml` over `vivr.toml`.
    Mod,
}

#[derive(Clone, Copy, Debug)]
pub enum Tipo {
    /// On or off, and the words written for them.
    SiNo(&'static str, &'static str),
    /// Least, most, step, decimals shown and unit. With "%" the number is shown times 100.
    Numero(f32, f32, f32, usize, &'static str),
    /// Name, value and the word written; after a `|`, other words the files may have for it.
    Lista(&'static [(Texto, f32, &'static str)]),
}

/// Which 3D a setting is of: with the other one it does nothing, so it is not shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Con {
    Todo,
    Normal,
    Alternos,
}

#[derive(Clone, Copy, Debug)]
pub struct Opcion {
    /// The key and the other names the file may use for it.
    pub claves: &'static [&'static str],
    pub donde: Donde,
    pub tipo: Tipo,
    /// What the mod does when no file says it.
    pub si_falta: f32,
    /// The value the mod comes with: what "reset" goes back to.
    pub fabrica: f32,
    pub nombre: Texto,
    pub texto: Texto,
    pub con: Con,
    /// Read only when the game starts.
    pub al_abrir: bool,
}

pub struct Grupo {
    pub nombre: Texto,
    pub opciones: &'static [Opcion],
}

pub struct Pagina {
    pub nombre: Texto,
    pub texto: Texto,
    pub grupos: &'static [Grupo],
}

const fn op(
    claves: &'static [&'static str],
    donde: Donde,
    tipo: Tipo,
    fabrica: f32,
    nombre: Texto,
    texto: Texto,
) -> Opcion {
    Opcion {
        claves,
        donde,
        tipo,
        si_falta: fabrica,
        fabrica,
        nombre,
        texto,
        con: Con::Todo,
        al_abrir: matches!(donde, Donde::Mod),
    }
}

impl Opcion {
    /// For a setting that the mod's code and the file it comes with start differently.
    const fn si_falta(mut self, v: f32) -> Self {
        self.si_falta = v;
        self
    }
    const fn con(mut self, con: Con) -> Self {
        self.con = con;
        self
    }
    const fn al_abrir(mut self) -> Self {
        self.al_abrir = true;
        self
    }
}

const G: Donde = Donde::Gafas;
const M: Donde = Donde::Mod;
const SI: Tipo = Tipo::SiNo("true", "false");
const ON: f32 = 1.0;
const OFF: f32 = 0.0;

#[rustfmt::skip]
pub static PAGINAS: &[Pagina] = &[
    Pagina {
        nombre: ("Imagen", "Picture"),
        texto: ("Nitidez, fluidez y sensación de 3D.", "Sharpness, smoothness and the feel of the 3D."),
        grupos: &[
            Grupo { nombre: ("Nitidez", "Sharpness"), opciones: &[
                op(&["sharpen", "nitidez"], G, Tipo::Numero(0.0, 1.0, 0.05, 0, "%"), 0.3,
                    ("Realzar los detalles", "Sharpen"),
                    ("Más alto se ve más definido; demasiado marca los bordes.", "Higher looks crisper; too much draws hard edges.")),
                op(&["sharp"], M, SI, ON,
                    ("Quitar los efectos de cámara", "No camera effects"),
                    ("Sin desenfoque de movimiento, viñeta, grano ni aberración mientras juegas en VR.", "No motion blur, vignette, grain or aberration while you play in VR.")),
                op(&["square_view", "vista_cuadrada"], G, SI, ON,
                    ("Dibujar solo lo que ves", "Draw only what you see"),
                    ("Usa todos los píxeles en lo que ven tus ojos: imagen más nítida.", "All the pixels go to what your eyes see: a sharper picture.")),
                op(&["square_margin"], G, Tipo::Numero(0.5, 1.5, 0.05, 0, "%"), 1.2,
                    ("Margen a los lados", "Room at the sides"),
                    ("Más alto quita el negro al girar rápido la cabeza; más bajo es más nítido.", "Higher keeps black out of fast head turns; lower is sharper.")),
                op(&["square_turn_need"], G, SI, ON,
                    ("Ensanchar solo si hace falta", "Widen only when needed"),
                    ("Al mirar despacio la imagen sigue nítida; puede asomar algo de negro en el borde. Apagado, se ensancha en cada giro.", "Looking round slowly, the picture stays sharp; a little black may show at the edge. Off, it widens in every turn.")),
                op(&["view_top", "vista_arriba"], G, Tipo::Numero(0.4, 1.0, 0.05, 0, "%"), 1.0,
                    ("Parte de arriba de la vista", "Top of the view"),
                    ("Más bajo recorta solo por arriba y da más nitidez al resto.", "Lower cuts only the top and makes the rest sharper.")),
                op(&["edge_fade", "borde_suave"], G, Tipo::Numero(0.0, 0.1, 0.01, 0, "%"), 0.0,
                    ("Bordes suaves", "Soft edges"),
                    ("Oscurece poco a poco el borde de la imagen.", "The picture's edge darkens little by little.")),
            ]},
            Grupo { nombre: ("Fluidez", "Smoothness"), opciones: &[
                op(&["fps_lock", "bloqueo_fps"], G, Tipo::Lista(&[
                        (("Libre", "Free"), 0.0, "off"), (("Mitad", "Half"), 2.0, "half|mitad"), (("Un tercio", "A third"), 3.0, "third|tercio")]), 0.0,
                    ("Ritmo del juego", "Game's pace"),
                    ("Lo ata a los Hz de las gafas: a 90 Hz, la mitad son 45 fps muy regulares.", "Tied to the headset's Hz: at 90 Hz, half is a very even 45 fps.")),
                op(&["dlss_center", "dlss_centro"], G, Tipo::Lista(&[
                        (("No", "Off"), 0.0, "0|off"), (("Grande", "Large"), 0.6, "0.6"), (("Medio", "Medium"), 0.5, "0.5"), (("Pequeño", "Small"), 0.4, "0.4")]), 0.0,
                    ("DLSS completo solo en el centro", "Full DLSS only in the middle"),
                    ("En pruebas: menos trabajo para la gráfica; los bordes de la vista salen menos finos. Cuanto más pequeño el centro, menos trabajo.", "Being tested: less work for the card; the edges of the view come out less fine. The smaller the middle, the less work.")),
                op(&["dlss_center_follow"], G, Tipo::Lista(&[
                        (("No", "Off"), 0.0, "off|no"), (("Al frente", "Straight ahead"), 1.0, "ahead|frente"), (("Donde miro", "Where I look"), 2.0, "eyes|ojos")]), 0.0,
                    ("El centro sigue", "The middle follows"),
                    ("En pruebas: «Donde miro» necesita unas gafas que vean tus ojos y, en SteamVR, compartir el seguimiento ocular con este PC.", "Being tested: \"Where I look\" needs a headset that sees your eyes and, in SteamVR, sharing eye tracking with this PC.")),
            ]},
            Grupo { nombre: ("3D normal", "Normal 3D"), opciones: &[
                op(&["stereo", "estereo", "3d"], G, SI, ON,
                    ("Relieve", "Depth"),
                    ("Apagado, los dos ojos ven la misma imagen plana.", "Off, both eyes see the same flat picture.")).si_falta(OFF).con(Con::Normal),
                op(&["stereo_strength"], G, Tipo::Numero(0.0, 3.0, 0.1, 0, "%"), 1.0,
                    ("Cantidad de relieve", "Amount of depth"),
                    ("100 % es la distancia real entre tus ojos.", "100% is the real distance between your eyes.")).con(Con::Normal),
                op(&["stereo_knee"], G, Tipo::Numero(0.0, 1.0, 0.1, 0, "%"), 0.0,
                    ("Relieve suave de cerca", "Softer depth up close"),
                    ("En pruebas: lo muy cercano (la cabina de un coche) deja de verse plano. Prueba 100 %.", "Being tested: things very close (a car's cabin) no longer look flat. Try 100%.")).con(Con::Normal),
                op(&["stereo_fill_wide"], G, Tipo::Numero(0.0, 4.0, 0.5, 1, "x"), 0.0,
                    ("Estirar el fondo junto a lo cercano", "Stretch the background by near things"),
                    ("En pruebas: rellena sin costura lo que un ojo ve detrás de algo cercano. 0 lo apaga; prueba 2.", "Being tested: fills what one eye sees behind something close, with no seam. 0 is off; try 2.")).con(Con::Normal),
                op(&["stereo_thin", "estereo_fino"], G, Tipo::Numero(0.0, 8.0, 1.0, 0, ""), 0.0,
                    ("Cables y cosas finas enteros", "Keep wires and thin things whole"),
                    ("En pruebas: lo fino toma la profundidad de su fondo y no sale roto. 0 lo apaga; prueba 2.", "Being tested: thin things take the depth of what is behind them, so they do not break up. 0 is off; try 2.")).con(Con::Normal),
                op(&["stereo_smooth"], G, Tipo::Numero(0.0, 8.0, 1.0, 0, ""), 0.0,
                    ("Bordes tranquilos", "Calm edges"),
                    ("En pruebas: menos parpadeo alrededor de postes y gente. 0 lo apaga; prueba 3.", "Being tested: less flicker round poles and people. 0 is off; try 3.")).con(Con::Normal),
                op(&["stereo_steady"], G, Tipo::Numero(0.0, 0.95, 0.05, 2, ""), 0.0,
                    ("Bordes quietos", "Steady edges"),
                    ("En pruebas: con Bordes tranquilos, quita el temblor del aire junto a los postes. 0 lo apaga; prueba 0,85.", "Being tested: with Calm edges, takes away the hot-air shimmer beside poles. 0 is off; try 0.85.")).con(Con::Normal),
                op(&["stereo_whole"], G, Tipo::Lista(&[
                        (("No", "Off"), 0.0, "0|off"), (("Reflejado", "Mirrored"), 1.0, "1"), (("Estirado", "Stretched"), 2.0, "2"), (("Como el relleno", "As the filling"), 3.0, "3")]), 0.0,
                    ("Fondo sin deformar", "Straight background"),
                    ("En pruebas: lo que hay detrás de algo cercano no se estira junto a su borde; los bordes tiemblan algo más. En lugar de Bordes tranquilos y Bordes quietos.", "Being tested: what is behind a near thing is no longer stretched beside its edge; edges shimmer a little more. In place of Calm edges and Steady edges.")).con(Con::Normal),
                op(&["move_between"], G, Tipo::Lista(&[
                        (("No", "Off"), 0.0, "false|off|no|0"), (("El mundo", "World"), 1.0, "true|on|1"), (("Todo", "All"), 2.0, "all")]), 0.0,
                    ("Imágenes intermedias", "In-between pictures"),
                    ("En pruebas: mueve la última imagen del juego hasta que llega la siguiente; coches y calles más fluidos. «El mundo» deja quietos tus brazos y la cabina.", "Being tested: moves the game's last picture on until the next one comes; smoother cars and streets. \"World\" leaves your arms and the cabin still.")).con(Con::Normal),
                op(&["stereo_far_depth"], G, SI, OFF,
                    ("Más relieve a lo lejos", "More depth far away"),
                    ("Más relieve en la gente y las calles, más o menos el mismo en tus manos.", "More depth on people and streets, about the same on your hands.")).con(Con::Normal),
                op(&["stereo_quick"], G, SI, ON,
                    ("Relieve con menos trabajo", "Depth with less work"),
                    ("La misma imagen con menos trabajo para la gráfica. Apágalo solo para comparar.", "The same picture with less work for the card. Turn it off only to compare.")).con(Con::Normal),
            ]},
            Grupo { nombre: ("3D de ojos alternos", "Alternate-eye 3D"), opciones: &[
                op(&["dlss_per_eye", "dlss_por_ojo"], G, SI, OFF,
                    ("Un DLSS para cada ojo", "A DLSS for each eye"),
                    ("Pelo y bordes más limpios. Usa más memoria de la gráfica.", "Cleaner hair and edges. Takes more of the card's memory.")).con(Con::Alternos),
                op(&["own_other_eye"], G, SI, OFF,
                    ("Segundo ojo hecho por el mod", "Second eye made by the mod"),
                    ("Manos y coches más enteros al moverse, sin depender de PureDark.", "Hands and cars stay whole as they move, without needing PureDark.")).con(Con::Alternos),
            ]},
            Grupo { nombre: ("Escenas y pantalla plana", "Scenes and the flat screen"), opciones: &[
                op(&["scenes_3d"], M, SI, ON,
                    ("Escenas en 3D", "Scenes in 3D"),
                    ("Estás dentro de la escena y miras con la cabeza. Apagado, se ve en la pantalla plana.", "You are inside the scene and look round with your head. Off, it is on the flat screen.")),
                op(&["screen_distance"], G, Tipo::Numero(0.5, 6.0, 0.1, 1, "m"), 2.2,
                    ("Distancia", "Distance"),
                    ("A cuánto está la pantalla de ti.", "How far from you the screen is.")),
                op(&["screen_width"], G, Tipo::Numero(1.0, 8.0, 0.1, 1, "m"), 3.84,
                    ("Ancho", "Width"),
                    ("El tamaño de la pantalla.", "How big the screen is.")).si_falta(3.2),
            ]},
        ],
    },
    Pagina {
        nombre: ("HUD y radar", "HUD and radar"),
        texto: ("Dónde y cómo ves la información del juego.", "Where and how you see the game's information."),
        grupos: &[
            Grupo { nombre: ("Panel", "Panel"), opciones: &[
                op(&["ui_panel", "panel_hud"], G, SI, ON,
                    ("HUD en un panel aparte", "HUD on its own panel"),
                    ("Los menús y el HUD flotan nítidos delante de ti.", "Menus and HUD float sharp in front of you.")),
                op(&["ui_distance"], G, Tipo::Numero(0.5, 4.0, 0.05, 2, "m"), 1.5,
                    ("Distancia", "Distance"),
                    ("A cuánto flota el panel.", "How far away the panel floats.")),
                op(&["ui_width"], G, Tipo::Numero(0.5, 4.0, 0.02, 2, "m"), 1.54,
                    ("Ancho", "Width"),
                    ("El tamaño del panel.", "How big the panel is.")).si_falta(1.4),
                op(&["ui_height"], G, Tipo::Numero(-1.0, 1.0, 0.02, 2, "m"), -0.24,
                    ("Altura", "Height"),
                    ("Desde tus ojos: negativo, más abajo.", "From your eyes: negative is lower.")).si_falta(-0.05),
                op(&["ui_follow_deg"], G, Tipo::Numero(0.0, 90.0, 5.0, 0, "°"), 20.0,
                    ("Seguir tu mirada", "Follow your gaze"),
                    ("Se mueve cuando miras más allá de estos grados. Con 0 va siempre delante.", "It moves once you look past this many degrees. With 0 it is always in front.")),
                op(&["ui_brightness"], G, Tipo::Numero(0.2, 2.0, 0.05, 0, "%"), 1.0,
                    ("Brillo", "Brightness"),
                    ("El brillo del panel.", "How bright the panel is.")),
            ]},
            Grupo { nombre: ("Radar, marcadores y menú VR", "Radar, markers and VR menu"), opciones: &[
                op(&["ui_wrist"], G, SI, ON,
                    ("Radar en la muñeca", "Radar on your wrist"),
                    ("Mira el dorso de tu muñeca izquierda, como un reloj: radar y munición.", "Look at the back of your left wrist, like a watch: radar and ammo.")),
                op(&["ui_dash"], G, SI, OFF,
                    ("Radar en el salpicadero", "Radar on the dash"),
                    ("En un vehículo el radar sale del panel y se queda en el salpicadero, como un GPS. Su sitio y tamaño: menú VR > Settings > HUD and screens > Radar.", "In a vehicle the radar leaves the panel and sits on the dash, like a GPS screen. Its place and size: VR menu > Settings > HUD and screens > Radar.")).si_falta(OFF),
                op(&["markers_in_world"], G, SI, ON,
                    ("Marcadores en su sitio", "Markers in their place"),
                    ("Cada marcador sale sobre el lugar que señala, no en el panel.", "Each marker shows over the place it points to, not on the panel.")),
                op(&["ui_hide_reticle"], G, SI, ON,
                    ("Ocultar la mira del juego", "Hide the game's crosshair"),
                    ("En VR se apunta con la mano.", "In VR you aim with your hand.")),
                op(&["menu_size"], M, Tipo::Lista(&[
                        (("Normal", "Normal"), 1.0, "1"), (("Grande", "Large"), 1.5, "1.5"), (("Doble", "Double"), 1.9, "2")]), 1.9,
                    ("Tamaño del menú VR", "VR menu size"),
                    ("El que se abre en el juego hundiendo las dos palancas.", "The one that opens in the game with both sticks held in.")),
            ]},
        ],
    },
    Pagina {
        nombre: ("Mandos", "Controllers"),
        texto: ("Palancas, agarres y vibración.", "Sticks, grips and vibration."),
        grupos: &[
            Grupo { nombre: ("Cómo juegas", "How you play"), opciones: &[
                op(&["control_mode"], M, Tipo::Lista(&[
                        (("Con las manos", "With your hands"), 0.0, "motion|movimiento|hands|manos"), (("Como un mando", "As a gamepad"), 1.0, "gamepad|pad|mando")]), 0.0,
                    ("Controles", "Controls"),
                    ("Con las manos: fundas, recarga y volante a mano. Como un mando: los botones del juego, también con un mando de Xbox, y ningún gesto.", "With your hands: holsters, reloading and steering by hand. As a gamepad: the game's own buttons, on an Xbox pad too, and no gestures.")),
                op(&["body_with_view"], M, Tipo::Lista(&[
                        (("Solo como un mando", "Only as a gamepad"), 0.0, "auto"), (("Siempre", "Always"), 1.0, "true|si|sí|yes|on|1"), (("Nunca", "Never"), 2.0, "false|no|off|0")]), 0.0,
                    ("El cuerpo sigue a la vista", "Body follows view"),
                    ("A pie y sin arma: andas hacia donde miras desde el primer momento, como con un arma en la mano. Al esprintar manda el juego. Probado con las gafas como un mando: va mejor así.", "On foot with empty hands: you walk where you look at once, as with a weapon in your hands. Sprinting is the game's own. Tried in a headset as a gamepad: better that way.")),
                op(&["pad_look"], M, SI, OFF,
                    ("Mirar alrededor al correr", "Look around while running"),
                    ("Como un mando, a pie: miras a los lados y sigues recto. Parado, el cuerpo gira rápido hacia donde miras. Apagado, se anda igual que con las manos.", "As a gamepad, on foot: look to the sides and keep running straight. Standing, the body turns quickly to where you look. Off, you walk just as with your hands.")),
            ]},
            Grupo { nombre: ("Moverse y girar", "Moving and turning"), opciones: &[
                op(&["snap_turn"], M, Tipo::Lista(&[
                        (("Suave", "Smooth"), 0.0, "0"), (("15°", "15°"), 15.0, "15"), (("30°", "30°"), 30.0, "30"),
                        (("45°", "45°"), 45.0, "45"), (("60°", "60°"), 60.0, "60"), (("90°", "90°"), 90.0, "90")]), 0.0,
                    ("Giro con la palanca", "Stick turning"),
                    ("Suave, o a saltos de estos grados si te mareas.", "Smooth, or in jumps of these degrees if it makes you sick.")),
                op(&["move_dir", "direccion_paso"], G, Tipo::Lista(&[
                        (("Donde miro", "Where I look"), 0.0, "head|cabeza"), (("Donde apunta la mano", "Where my hand points"), 1.0, "hand|mano|mando")]), 0.0,
                    ("Andar hacia", "Walk towards"),
                    ("Lo que manda al empujar la palanca izquierda.", "What leads when you push the left stick.")).si_falta(1.0),
                op(&["look_back"], M, SI, ON,
                    ("Mirar atrás", "Look back"),
                    ("Palanca derecha hacia ti: a pie te giras; en un vehículo ves lo de atrás.", "Right stick towards you: on foot you turn round; in a vehicle you see behind.")),
                op(&["dead_zone"], G, Tipo::Numero(0.0, 0.5, 0.01, 0, "%"), 0.12,
                    ("Zona muerta", "Dead zone"),
                    ("Súbela si el personaje anda solo.", "Raise it if the character walks by itself.")),
            ]},
            Grupo { nombre: ("Botones", "Buttons"), opciones: &[
                op(&["grip_wheel", "rueda_agarre"], G, SI, ON,
                    ("Rueda de armas con el agarre", "Weapon wheel on the grip"),
                    ("A pie, mantén el agarre izquierdo sin nada que coger.", "On foot, hold the left grip with nothing to take.")),
                op(&["wheel_3d"], M, SI, ON,
                    ("Rueda de armas en 3D", "Weapon wheel in 3D"),
                    ("Se abre sobre la vista. Apagado, el juego pasa a la pantalla plana.", "It opens over the view. Off, the game goes to the flat screen.")),
                op(&["right_grip", "agarre_derecho"], G, SI, OFF,
                    ("Cubrirse con el agarre derecho", "Take cover with the right grip"),
                    ("Además de coger cosas, hace de RB.", "Besides taking things, it works as RB.")).si_falta(ON),
                op(&["left_grip", "agarre_izquierdo"], G, SI, OFF,
                    ("LB con el agarre izquierdo", "LB on the left grip"),
                    ("Además de coger cosas, hace de LB.", "Besides taking things, it works as LB.")).si_falta(ON),
                op(&["b_bullet_time", "b_tiempo_bala"], G, SI, ON,
                    ("Tiempo bala con B", "Bullet time on B"),
                    ("A pie, el botón B activa la habilidad.", "On foot, the B button sets it off.")),
                op(&["phone_stick", "palanca_movil"], G, SI, ON,
                    ("Móvil con la palanca", "Phone on the stick"),
                    ("Con el móvil en la mano, la palanca derecha mueve el menú y B vuelve atrás.", "With the phone out, the right stick moves in its menu and B goes back.")),
                op(&["frame_controller", "mando_frame"], G, SI, ON,
                    ("Mandos de Steam Frame", "Steam Frame controllers"),
                    ("Con SteamVR: cada botón es el del mando de Xbox con su mismo nombre, y los agarres son tus manos (fundas, volante, coger cosas).", "With SteamVR: every button is the Xbox pad's button of the same name, and the grips are your hands (holsters, steering wheel, picking things up).")).si_falta(ON),
            ]},
            Grupo { nombre: ("Mando emparejado con las gafas", "Gamepad paired to the headset"), opciones: &[
                op(&["net_pad"], G, SI, OFF,
                    ("Recibir ese mando", "Take that gamepad"),
                    ("Un programa en las gafas lo envía por tu red. Escribe tu clave en net_pad_key, en vivr_host.toml; sin ella no funciona. Guía: tools/headset_pad/README.md.", "A program on the headset sends it over your network. Write your key in net_pad_key, in vivr_host.toml; it does nothing without one. Guide: tools/headset_pad/README.md.")),
                op(&["net_pad_rumble"], G, Tipo::Numero(0.0, 1.0, 0.1, 0, "%"), 1.0,
                    ("Vibración de ese mando", "That gamepad's rumble"),
                    ("La del juego. Con 0 % no vibra.", "The game's own. With 0% it does not shake.")),
                op(&["net_pad_port"], G, Tipo::Numero(1024.0, 65535.0, 1.0, 0, ""), 28771.0,
                    ("Puerto de red", "Network port"),
                    ("El mismo que en las gafas. Cámbialo solo si otro programa lo usa.", "The same as on the headset. Change it only if another program uses it.")),
            ]},
            Grupo { nombre: ("Vibración", "Vibration"), opciones: &[
                op(&["vibration"], G, Tipo::Numero(0.0, 1.0, 0.1, 0, "%"), 1.0,
                    ("Fuerza", "Strength"),
                    ("Con 0 % no vibran.", "With 0% they do not shake.")),
                op(&["gun_rumble"], M, SI, ON,
                    ("Cada arma, la suya", "Each gun its own"),
                    ("Cada tipo de arma vibra distinto, y solo en la mano que la lleva.", "Every kind of gun shakes its own way, only in the hands that hold it.")),
            ]},
        ],
    },
    Pagina {
        nombre: ("Cuerpo y vista", "Body and view"),
        texto: ("Tu altura, tu postura y cómo te sigue el personaje.", "Your height, your posture and how the character follows you."),
        grupos: &[
            Grupo { nombre: ("Tus medidas", "Your measures"), opciones: &[
                op(&["player_height"], M, Tipo::Numero(1.2, 2.3, 0.01, 2, "m"), 0.0,
                    ("Altura", "Height"),
                    ("La mide el menú VR del juego en Settings > Body > Calibrate; aquí la ajustas.", "The game's VR menu measures it in Settings > Body > Calibrate; fine-tune it here.")),
                op(&["arm_length"], M, Tipo::Numero(0.4, 0.9, 0.01, 2, "m"), 0.0,
                    ("Largo del brazo", "Arm length"),
                    ("Del hombro a la muñeca. Se mide igual.", "From shoulder to wrist. Measured the same way.")),
                op(&["seated"], M, SI, OFF,
                    ("Jugar sentado", "Play seated"),
                    ("Tú en la silla y el personaje de pie.", "You on a chair, the character standing.")),
            ]},
            Grupo { nombre: ("El personaje te sigue", "The character follows you"), opciones: &[
                op(&["drawn_size"], M, SI, OFF,
                    ("Manos a tamaño real", "Hands at real size"),
                    ("En pruebas: pone las manos del personaje justo en tus mandos; hoy se van de 2 a 4 cm.", "Being tested: puts the character's hands right on your controllers; now they are 2 to 4 cm off.")),
                op(&["head_position"], M, SI, ON,
                    ("Agacharte y asomarte", "Crouch and lean"),
                    ("Si te mueves de verdad, la vista va contigo.", "When you really move, the view goes with you.")),
                op(&["body_lean"], M, SI, ON,
                    ("El cuerpo te imita", "The body copies you"),
                    ("El cuerpo del personaje también se agacha y se inclina.", "The character's body crouches and leans too.")),
                op(&["room_follow"], M, SI, ON,
                    ("Andar por la habitación", "Walk in your room"),
                    ("El personaje se queda debajo de ti cuando te mueves.", "The character stays under you as you move.")),
                op(&["turn_body"], M, SI, ON,
                    ("El cuerpo gira contigo", "The body turns with you"),
                    ("Parado, se gira cuando miras muy a un lado.", "Standing still, it turns when you look far to a side.")),
                op(&["turn_angle"], M, Tipo::Numero(10.0, 150.0, 5.0, 0, "°"), 45.0,
                    ("Cuánto mirar para que gire", "How far before it turns"),
                    ("Con más grados, el cuerpo tarda más en seguirte.", "With more degrees the body takes longer to follow.")),
                op(&["strafe"], M, SI, ON,
                    ("Andar de lado", "Sidestep"),
                    ("De lado y hacia atrás el cuerpo sigue mirando al frente.", "Sideways and backwards, the body keeps facing ahead.")),
            ]},
            Grupo { nombre: ("Cámara a pie", "Camera on foot"), opciones: &[
                op(&["camera"], M, Tipo::Lista(&[
                        (("Primera persona", "First person"), 0.0, "first|1|primera|first_person"), (("Tercera persona", "Third person"), 1.0, "third|3|tercera|third_person")]), 0.0,
                    ("Vista a pie", "View on foot"),
                    ("En tercera persona ves a tu personaje desde atrás y juegas con los botones. Aún atraviesa las paredes.", "In third person you see your character from behind and play with the buttons. It still goes through walls.")),
                op(&["third_distance"], M, Tipo::Numero(1.0, 6.0, 0.1, 1, "m"), 2.5,
                    ("Distancia en tercera persona", "Third-person distance"),
                    ("Cuánto queda detrás del personaje.", "How far behind the character.")),
                op(&["third_height"], M, Tipo::Numero(-0.5, 2.0, 0.05, 2, "m"), 0.35,
                    ("Altura en tercera persona", "Third-person height"),
                    ("Desde los ojos del personaje: negativo, más abajo.", "From the character's eyes: negative is lower.")),
                op(&["third_side"], M, Tipo::Numero(-1.0, 1.0, 0.05, 2, "m"), 0.3,
                    ("A un lado en tercera persona", "Third-person side"),
                    ("Hacia la derecha: negativo, a la izquierda.", "To the right: negative is to the left.")),
            ]},
            Grupo { nombre: ("Vista", "View"), opciones: &[
                op(&["steady_view"], M, SI, ON,
                    ("Vista firme", "Steady view"),
                    ("A pie, solo giran la vista tu cabeza y la palanca derecha.", "On foot, only your head and the right stick turn the view.")),
                op(&["eye_walls"], M, SI, ON,
                    ("No atravesar paredes", "No looking through walls"),
                    ("Tus ojos se quedan a este lado del muro.", "Your eyes stay on your side of the wall.")),
                op(&["eye_doors"], M, SI, ON,
                    ("Ni puertas", "Nor through doors"),
                    ("Lo mismo delante de una puerta. Necesita el ajuste de arriba.", "The same before a door. It needs the setting above.")),
                op(&["head_hide"], M, SI, ON,
                    ("Ocultar tu cabeza", "Hide your head"),
                    ("Para que no tape la vista.", "So that it does not block the view.")),
                op(&["hide_clothes"], M, SI, OFF,
                    ("Ocultar la ropa", "Hide clothes"),
                    ("Quita la ropa al personaje con la RV encendida y se la vuelve a poner después. El juego lo ve sin ropa mientras tanto.", "Takes the character's clothes off while VR is on and puts them back on after. The game sees the character undressed meanwhile.")).si_falta(OFF),
            ]},
        ],
    },
    Pagina {
        nombre: ("Armas", "Weapons"),
        texto: ("Apuntar, disparar y recargar con las manos.", "Aiming, firing and reloading with your hands."),
        grupos: &[
            Grupo { nombre: ("Apuntar y disparar", "Aiming and firing"), opciones: &[
                op(&["two_hand"], M, SI, ON,
                    ("Armas largas a dos manos", "Long guns with both hands"),
                    ("La otra mano sujeta el cañón al acercarla.", "The other hand holds the barrel when you bring it close.")),
                op(&["virtual_stock"], M, Tipo::Lista(&[
                        (("No", "Off"), 0.0, "0"), (("Poco", "Low"), 1.0, "1"), (("Medio", "Medium"), 2.0, "2"), (("Mucho", "High"), 3.0, "3")]), 2.0,
                    ("Culata virtual", "Virtual stock"),
                    ("Un arma larga a dos manos tiembla menos.", "A long gun held with both hands trembles less.")),
                op(&["aim_dot"], M, Tipo::SiNo("auto", "off"), OFF,
                    ("Punto de impacto", "Aim dot"),
                    ("Un punto donde va a dar la bala.", "A dot where the bullet will hit.")).si_falta(ON),
                op(&["aim_dot_alpha"], M, Tipo::Numero(0.2, 1.0, 0.05, 0, "%"), 1.0,
                    ("Opacidad del punto", "Aim dot opacity"),
                    ("Cuánto tapa el punto de impacto lo que tiene detrás. Al 100 % no deja ver nada.", "How much the aim dot hides what is behind it. At 100 % nothing shows through.")),
                op(&["blade_swing"], M, SI, ON,
                    ("Cuchillos y bates con el brazo", "Knives and bats by arm"),
                    ("Mantén el gatillo derecho y da el golpe con el brazo. Apagado ataca el gatillo.", "Hold the right trigger and swing your arm to hit. Off, the trigger attacks.")),
                op(&["scope"], M, SI, ON,
                    ("Mira telescópica", "Rifle scope"),
                    ("Acerca el fusil de precisión al ojo y miras por ella.", "Bring a sniper rifle to your eye and look through it.")),
                op(&["scope_zoom"], M, Tipo::Numero(2.0, 10.0, 0.5, 1, "x"), 4.0,
                    ("Aumentos de la mira", "Scope zoom"),
                    ("Cuántas veces acerca.", "How many times closer.")),
                op(&["gun_kick"], M, Tipo::Numero(0.0, 2.0, 0.25, 0, "%"), 1.0,
                    ("Retroceso", "Recoil"),
                    ("Cuánto salta el arma en tus manos. Con 0 % nada.", "How much the gun jumps in your hands. 0% turns it off.")),
                op(&["no_spread"], M, Tipo::Lista(&[
                        (("No", "Off"), 0.0, "0"), (("Menos escopetas", "Not shotguns"), 1.0, "1"), (("Todas", "All guns"), 2.0, "2")]), 2.0,
                    ("Balas rectas", "Straight bullets"),
                    ("Van justo donde apuntas, sin la dispersión del juego.", "They go exactly where you aim, without the game's spread.")),
                op(&["fire_rate"], M, SI, ON,
                    ("Cadencia real", "Real fire rate"),
                    ("Las armas disparan igual de rápido con cualquier número de fps.", "Guns fire as fast as they should at any fps.")),
            ]},
            Grupo { nombre: ("Recargar", "Reloading"), opciones: &[
                op(&["reload_only_hand"], M, SI, ON,
                    ("Recargar solo a mano", "Reload only by hand"),
                    ("Coges el cargador del cinturón y lo metes en el arma.", "You take the magazine from your belt and put it in the gun.")),
                op(&["rack_slide"], M, SI, ON,
                    ("Tirar de la corredera", "Pull the slide"),
                    ("En las pistolas, si estaban vacías.", "On pistols that were empty.")),
                op(&["pull_bolt"], M, SI, ON,
                    ("Tirar del cerrojo", "Pull the bolt"),
                    ("En fusiles y subfusiles, si estaban vacíos.", "On rifles and submachine guns that were empty.")),
                op(&["pump_shots"], M, SI, ON,
                    ("Bombear la escopeta", "Pump the shotgun"),
                    ("Después de cada disparo.", "After every shot.")),
                op(&["loose_rounds"], M, SI, ON,
                    ("Cartuchos de uno en uno", "Rounds one by one"),
                    ("En escopetas y revólveres. Apagado entran todos a la vez.", "On shotguns and revolvers. Off, all of them go in at once.")),
                op(&["break_open"], M, SI, ON,
                    ("Abrir las de dos cañones", "Open double barrels"),
                    ("Cierra el agarre izquierdo en los cañones y tira hacia abajo. Para cerrarla, súbelos.", "Close your left grip on the barrels and pull down. Lift them to shut it.")),
                op(&["mag_show"], M, SI, ON,
                    ("Ver el cargador en la mano", "See the magazine in your hand"),
                    ("Desde el cinturón hasta el arma.", "From your belt to the gun.")),
                op(&["mag_drops"], M, SI, ON,
                    ("El vacío se cae", "The empty one drops"),
                    ("El cargador vacío sale solo del arma.", "The empty magazine falls out by itself.")),
                op(&["reload_sounds"], M, SI, ON,
                    ("Sonidos de recarga", "Reload sounds"),
                    ("Los del juego, también a mano.", "The game's own, by hand too.")),
            ]},
            Grupo { nombre: ("Llevarlas", "Carrying them"), opciones: &[
                op(&["gun_fingers"], M, SI, ON,
                    ("Dedos según el arma", "Fingers on each gun"),
                    ("La mano izquierda sujeta cada arma a su manera.", "Your left hand holds each gun its own way.")),
                op(&["gun_on_back"], M, SI, ON,
                    ("Arma larga a la espalda", "Long gun on your back"),
                    ("Al sacar la pistola o el móvil, no se queda en la otra mano.", "With the pistol or the phone out, it does not stay in the other hand.")),
                op(&["holster_instant"], M, SI, OFF,
                    ("Sacar el arma al instante", "Draw at once"),
                    ("Sin la animación del juego.", "Without the game's animation.")).si_falta(ON),
            ]},
        ],
    },
    Pagina {
        nombre: ("Mundo y vehículos", "World and vehicles"),
        texto: ("Conducir, abrir puertas y usar las cosas con las manos.", "Driving, opening doors and using things with your hands."),
        grupos: &[
            Grupo { nombre: ("Con tus manos", "With your hands"), opciones: &[
                op(&["hand_doors"], M, SI, ON,
                    ("Puertas", "Doors"),
                    ("Agarra la puerta y muévela, o empújala.", "Take hold of a door and move it, or push it.")),
                op(&["hand_grab"], M, SI, ON,
                    ("Coger objetos", "Pick things up"),
                    ("Cosas pequeñas y sueltas, que también puedes lanzar.", "Small loose things, which you can throw too.")),
                op(&["hand_throw"], M, SI, ON,
                    ("Lanzar granadas", "Throw grenades"),
                    ("Vuelan según el gesto de tu brazo.", "They fly the way your arm throws them.")),
                op(&["climb_hands"], M, SI, ON,
                    ("Escaleras de mano", "Ladders"),
                    ("Agarra un peldaño y tira hacia abajo para subir.", "Take a rung and pull down to climb.")),
                op(&["body_food"], M, SI, ON,
                    ("Comer y curarte", "Food and medicine"),
                    ("De la izquierda del pecho a la boca, con el agarre cerrado.", "From the left of your chest to your mouth, grip closed.")),
                op(&["phone_face"], M, SI, ON,
                    ("El móvil te mira", "The phone faces you"),
                    ("La pantalla se gira hacia tus ojos.", "Its screen turns to your eyes.")),
                op(&["guides"], M, SI, ON,
                    ("Luces de ayuda", "Guide lights"),
                    ("Anillos sobre el cargador, las puertas y lo que tienes a mano.", "Rings on the magazine, doors and things in reach.")),
            ]},
            Grupo { nombre: ("Vehículos", "Vehicles"), opciones: &[
                op(&["wheel_hand", "volante_mano"], G, SI, ON,
                    ("Volante con la mano", "Steer by hand"),
                    ("Cierra el agarre derecho en el volante y gíralo.", "Close the right grip on the wheel and turn it.")),
                op(&["wheel_two_hands", "volante_dos_manos"], G, SI, ON,
                    ("Volante con las dos manos", "Both hands on the wheel"),
                    ("Apagado, el agarre izquierdo es siempre la pistola.", "Off, the left grip is always the pistol's.")),
                op(&["steer_calm"], G, Tipo::Lista(&[
                        (("No", "Off"), 0.0, "off|0"), (("Bajo", "Low"), 1.0, "low|1"), (("Medio", "Medium"), 2.0, "medium|2"), (("Alto", "High"), 3.0, "high|3")]), 2.0,
                    ("Dirección suave", "Calm steering"),
                    ("La palanca gira el volante con más calma.", "The stick turns the wheel more gently.")),
                op(&["stick_drive", "conducir_palanca"], G, SI, ON,
                    ("Conducir con la palanca", "Drive with the stick"),
                    ("Izquierda: acelerar, frenar y girar. La mano derecha queda para disparar.", "Left: speed up, brake and turn. The right hand is free to shoot.")),
                op(&["veh_draw"], M, SI, ON,
                    ("Sacar la pistola en el coche", "Draw in the car"),
                    ("Con el agarre izquierdo.", "With the left grip.")),
                op(&["veh_gun_stays"], M, SI, ON,
                    ("La pistola se queda en la mano", "The pistol stays in your hand"),
                    ("Apagado, se guarda al soltar el agarre.", "Off, it goes away when you let go of the grip.")),
                op(&["bike_lean"], M, SI, ON,
                    ("Inclinarte en la moto", "Lean on the bike"),
                    ("Mueve el peso del piloto con tu cuerpo.", "Your body moves the rider's weight.")),
                op(&["chute_turns"], M, SI, ON,
                    ("Girar con el paracaídas", "Turn with the parachute"),
                    ("Apagado, la vista no gira sola.", "Off, the view does not turn by itself.")),
            ]},
            Grupo { nombre: ("Cámara en vehículos", "Camera in vehicles"), opciones: &[
                op(&["veh_camera"], M, Tipo::Lista(&[
                        (("Primera persona", "First person"), 0.0, "first|1|primera|first_person"), (("Tercera persona", "Third person"), 1.0, "third|3|tercera|third_person")]), 0.0,
                    ("Vista en vehículos", "View in vehicles"),
                    ("Aparte de la de a pie. En tercera persona ves el vehículo desde atrás.", "Apart from the one on foot. In third person you see the vehicle from behind.")),
                op(&["veh_entry_view"], M, Tipo::Lista(&[
                        (("Primera persona", "First person"), 0.0, "first|1|primera|first_person"), (("Tercera persona", "Third person"), 1.0, "third|3|tercera|third_person")]), 0.0,
                    ("Vista al subir y bajar", "View getting in and out"),
                    ("En tercera persona ves al personaje subir (y hacer el puente) desde atrás, hasta que el coche arranca. Al bajar, hasta que está de pie.", "In third person you see the character get in (and hotwire) from behind, until the car is ready. Getting out, until it stands.")),
                op(&["veh_exit_out"], M, SI, OFF,
                    ("Bajar mirando hacia fuera", "Get out facing out"),
                    ("Al bajar de un coche sigues en primera persona y la vista gira de golpe hacia fuera del coche. Con esto, bajar nunca se ve desde atrás.", "Getting out of a car stays first person and the view turns at once to face away from the car. With this on, getting out is never seen from behind.")),
                op(&["veh_ride"], M, Tipo::Lista(&[
                        (("Apagado", "Off"), 0.0, "off|false|no|0"), (("Poco", "Low"), 1.0, "low|1"), (("Medio", "Medium"), 2.0, "medium|true|on|2"), (("Mucho", "High"), 3.0, "high|3")]), 2.0,
                    ("Viaje estable", "Steady ride"),
                    ("En carreteras con baches, las sacudidas rápidas del vehículo no llegan a la vista. Tu cabeza nunca se suaviza.", "On bumpy roads the vehicle's fast shaking is kept out of the view. Your own head is never smoothed.")),
                op(&["third_veh_distance"], M, Tipo::Numero(2.0, 12.0, 0.25, 2, "m"), 5.0,
                    ("Distancia al vehículo", "Distance from the vehicle"),
                    ("En tercera persona, cuánto queda detrás.", "In third person, how far behind.")),
                op(&["third_veh_height"], M, Tipo::Numero(0.0, 4.0, 0.1, 1, "m"), 1.2,
                    ("Altura sobre el vehículo", "Height over the vehicle"),
                    ("En tercera persona, cuánto queda por encima.", "In third person, how far above.")),
                op(&["third_place"], M, Tipo::Lista(&[
                        (("La del juego", "The game's"), 1.0, "game|juego"), (("La del mod", "The mod's"), 0.0, "own|mod|propia")]), 1.0,
                    ("Sitio de la vista desde atrás", "Place of the view from behind"),
                    ("La del juego: donde está la cámara del propio juego, que no se mete en las paredes (las distancias de arriba no cuentan). Tu cabeza sigue girando la vista.", "The game's: where the game's own camera is, which stays out of walls (the distances above do not count). Your head still turns the view.")),
                op(&["third_walls"], M, SI, ON,
                    ("La vista del mod evita paredes", "The mod's view avoids walls"),
                    ("Con el sitio del mod, la vista se acerca ante un muro o se va a un lado; sin sitio, subir y bajar se ve en primera persona.", "With the mod's place, the view comes in before a wall or goes to a side; with no room, getting in and out is seen in first person.")),
                op(&["crash_cinematic"], M, SI, ON,
                    ("Escena de los choques", "Crash shot"),
                    ("Tras un choque fuerte ves la cámara lenta del juego en la pantalla plana. Apagado, sigues en primera persona.", "After a hard crash you see the game's slow motion on the flat screen. Off, you stay in first person.")),
                op(&["veh_calm_entry"], M, SI, ON,
                    ("Subir con calma", "Calm way in"),
                    ("Al subir, la vista va al asiento de una vez, sin seguir la cabeza del personaje.", "Getting in, the view goes to the seat in one movement, not after the character's head.")),
                op(&["veh_entry_hide"], M, SI, ON,
                    ("Ocultar el torso al subir", "Hide the torso getting in"),
                    ("Hasta que tu vista y la cabeza del personaje coinciden, para no verle la espalda ni el cuello.", "Until your view and the character's head are together, so you do not see its back or neck.")),
                op(&["veh_entry_unseen"], M, SI, OFF,
                    ("Personaje invisible al subir (en pruebas)", "Unseen getting in (being tested)"),
                    ("Al subir a un vehículo en primera persona no se dibuja tu personaje hasta que se sienta a conducir.", "Getting into a vehicle in first person your character is not drawn until it sits and drives.")),
                op(&["veh_entry_path"], M, SI, OFF,
                    ("Vista propia al subir (en pruebas)", "The view's own way in (being tested)"),
                    ("Con el personaje invisible al subir: la vista baja despacio hacia el salpicadero mientras dura el puente y sube una vez al arrancar.", "With the character unseen getting in: the view sinks slowly towards the dash while a hotwire lasts and rises once as the engine starts.")),
                op(&["veh_entry_arms"], M, SI, ON,
                    ("Brazos del juego al subir", "The game's arms getting in"),
                    ("Al subir a un vehículo los brazos son los del personaje (la puerta, el puente) hasta que se sienta a conducir.", "Getting into a vehicle the arms are the character's own (the door, the hotwire) until it sits and drives.")),
                op(&["veh_hand_idles"], M, SI, OFF,
                    ("Gestos del juego al volante", "The game's idle gestures at the wheel"),
                    ("Con las manos libres en el coche: deja que el juego lleve una mano al regazo cuando quiera. Apagado, el mod desactiva esos gestos (puede quedar alguno).", "With the grip toggle in a car: lets the game take a hand to the lap when it likes. Off, those gestures are switched off (one may still play).")),
                op(&["arms_in_vehicle"], M, SI, OFF,
                    ("El agarre suelta la mano (en pruebas)", "A grip frees the hand (being tested)"),
                    ("En un vehículo, una pulsación corta del agarre deja esa mano seguir a su mando; otra la devuelve al volante. Las armas salen con el botón superior izquierdo (LB).", "In a vehicle a short press of a grip lets that hand follow its controller; another puts it back on the wheel. Weapons come with the left bumper.")),
                op(&["veh_hands_hold"], M, SI, ON,
                    ("Manos sujetas al volante", "Hands held on the wheel"),
                    ("Con la opción anterior, en un coche: el mod sujeta tus manos al volante y giran con él. Apagado, los brazos son los del juego.", "With the option above, in a car: the mod holds your hands on the wheel and they turn with it. Off, the arms are the game's own.")),
                op(&["veh_lean_hide"], M, SI, OFF,
                    ("Ocultar el torso si se inclina", "Hide the torso as it leans"),
                    ("Cuando el personaje se echa adelante solo y tapa la vista.", "When the character leans ahead by itself and blocks the view.")),
                op(&["veh_trunk_back"], M, Tipo::Numero(0.0, 0.25, 0.01, 2, "m"), 0.0,
                    ("Torso atrás en el asiento", "Torso back in the seat"),
                    ("En prueba: sentado en un coche, el torso del personaje se echa atrás esta distancia, con la ropa, y sale de tu vista. 0 lo apaga.", "Being tested: seated in a car, the character's torso leans back this far, clothes and all, out of your view. 0 is off.")),
            ]},
            Grupo { nombre: ("Partida", "Session"), opciones: &[
                op(&["back_on_respawn"], M, SI, ON,
                    ("Volver a VR al reaparecer", "Back to VR after dying"),
                    ("La VR se enciende sola después de morir.", "VR comes back on by itself.")),
                op(&["test_time"], M, Tipo::Lista(&[
                        (("Corre", "Runs"), 0.0, "off|false|no|"), (("Mañana 09:00", "Morning 09:00"), 541.0, "09:00|9:00"), (("Mediodía 12:00", "Noon 12:00"), 721.0, "12:00"), (("Tarde 18:30", "Evening 18:30"), 1111.0, "18:30"), (("Noche 23:00", "Night 23:00"), 1381.0, "23:00")]), 0.0,
                    ("Hora del día fija", "Fixed time of day"),
                    ("Para comparar ajustes con la misma luz: al entrar en la partida el reloj se pone a esa hora y se para. Quítalo para las misiones.", "To compare settings in the same light: once you are in the game the clock is set to that time and stopped. Turn off for missions.")),
                op(&["test_weather"], M, Tipo::Lista(&[
                        (("Cambia", "Changes"), 0.0, "off|false|no|"), (("Despejado", "Clear"), 1.0, "Clear|clear"), (("Cubierto", "Overcast"), 2.0, "Overcast|overcast"), (("Lluvia", "Rain"), 3.0, "Rain|rain")]), 0.0,
                    ("Tiempo fijo", "Fixed weather"),
                    ("El mismo tiempo en cada partida. Quítalo para las misiones.", "The same weather at every launch. Turn off for missions.")),
                op(&["traffic"], M, Tipo::Numero(0.0, 1.0, 0.05, 0, "%"), 1.0,
                    ("Tráfico", "Traffic"),
                    ("Menos vehículos en marcha y aparcados, para comparar la velocidad. Nunca más que lo que dio el arranque. Los que ya están siguen hasta perderse de vista. 100 % para las misiones.", "Fewer moving and parked vehicles, to compare speed. Never more than the launch gave. Those there stay until out of sight. 100 % in missions.")),
            ]},
        ],
    },
    Pagina {
        nombre: ("Avanzado", "Advanced"),
        texto: ("Solo si algo se ve o va mal. Lo normal es no tocarlo.", "Only if something looks or works wrong. Best left alone."),
        grupos: &[
            Grupo { nombre: ("Si la imagen tiembla o el mundo se mueve contigo", "If the picture shakes or the world moves with you"), opciones: &[
                op(&["delay_frames"], G, Tipo::Numero(0.0, 8.0, 1.0, 0, ""), 1.0,
                    ("Retraso de la imagen", "Picture delay"),
                    ("Si tiembla al girar la cabeza, prueba 0, 1, 2 o 3.", "If it shakes when you turn your head, try 0, 1, 2 or 3.")),
                op(&["image_scale"], G, Tipo::Numero(0.5, 2.0, 0.01, 0, "%"), 1.0,
                    ("Tamaño de la imagen", "Picture size"),
                    ("Tócalo si el mundo se mueve al girar la cabeza.", "Change it if the world moves as you turn your head.")),
                op(&["fov_margin"], G, Tipo::Numero(0.8, 1.5, 0.01, 0, "%"), 1.0,
                    ("Campo de visión", "Field of view"),
                    ("Cuánto más ancho dibuja el juego que tus gafas.", "How much wider than your headset the game draws.")).si_falta(1.1),
                op(&["predict_ms"], G, Tipo::Numero(0.0, 60.0, 1.0, 0, "ms"), 0.0,
                    ("Adelantar la cabeza", "Predict the head"),
                    ("Calcula dónde estará tu cabeza dentro de este tiempo.", "Works out where your head will be this long from now.")),
                op(&["head_filter", "filtro_cabeza"], G, SI, ON,
                    ("Quitar el temblor de la cabeza", "Steady the head"),
                    ("Con la cabeza quieta, la imagen no vibra.", "With the head still, the picture does not tremble.")),
                op(&["square_turn_ms"], G, Tipo::Numero(0.0, 200.0, 10.0, 0, "ms"), 80.0,
                    ("Ensanchar al girar", "Wider while turning"),
                    ("Súbelo si ves negro en el borde al girar la cabeza.", "Raise it if black shows at the edge as you turn your head.")),
                op(&["puredark_near"], G, Tipo::Numero(0.0, 1.5, 0.05, 2, "m"), 0.75,
                    ("PureDark: respetar lo cercano", "PureDark: leave near things"),
                    ("Lo que está más cerca que esto no lo fabrica PureDark.", "PureDark does not make anything nearer than this.")).con(Con::Alternos),
            ]},
            Grupo { nombre: ("Funcionamiento", "How it works"), opciones: &[
                op(&["mode"], G, Tipo::Lista(&[
                        (("Automático", "Automatic"), 0.0, "auto"), (("Pantalla", "Screen"), 1.0, "screen|pantalla"), (("VR", "VR"), 2.0, "vr")]), 0.0,
                    ("Lo que ves en las gafas", "What the headset shows"),
                    ("Automático: VR al jugar y pantalla plana en los menús.", "Automatic: VR while playing, a flat screen in menus.")),
                op(&["controllers", "mandos"], G, SI, ON,
                    ("Usar los mandos de las gafas", "Use the headset's controllers"),
                    ("Apagado, juegas con mando de Xbox o teclado.", "Off, you play with an Xbox pad or the keyboard.")).al_abrir(),
                op(&["ui_capture", "hud_propio"], G, SI, ON,
                    ("Sacar el HUD de la imagen", "Take the HUD out of the picture"),
                    ("Hace falta para el panel del HUD y para dibujar solo lo que ves.", "The HUD panel and drawing only what you see need it.")).al_abrir(),
                op(&["start_fixes"], G, SI, ON,
                    ("Arreglos al abrir el juego", "Fixes at the start"),
                    ("Evitan dos fallos que a veces cierran el juego al empezar.", "They avoid two faults that sometimes close the game as it opens.")).al_abrir(),
                op(&["hdr_off"], G, SI, ON,
                    ("Jugar sin HDR", "Play without HDR"),
                    ("Con HDR, en las gafas los colores salen apagados y el HUD parpadea.", "With HDR the headset shows dull colours and the HUD flickers.")).al_abrir(),
                op(&["hotkeys"], G, SI, ON,
                    ("Teclas del mod", "The mod's keys"),
                    ("Ctrl+Alt con las flechas, Inicio, Fin, Insertar y RePág/AvPág.", "Ctrl+Alt with the arrows, Home, End, Insert and PageUp/PageDown.")),
                op(&["stats"], G, SI, ON,
                    ("Datos en el registro", "Numbers in the log"),
                    ("Una línea cada 10 segundos. Ayuda a buscar fallos.", "A line every 10 seconds. It helps to find faults.")),
            ]},
        ],
    },
];

/// Measured by the player: "reset" leaves them alone.
const MEDIDAS: [&str; 2] = ["player_height", "arm_length"];

impl Opcion {
    pub fn clave(&self) -> &'static str {
        self.claves[0]
    }

    pub fn es_medida(&self) -> bool {
        MEDIDAS.contains(&self.clave())
    }

    /// The value of a word of the file, as the mod understands it.
    fn entender(&self, palabra: &str) -> Option<f32> {
        let p = palabra.to_lowercase();
        let si = match p.as_str() {
            "true" | "1" | "si" | "sí" | "yes" | "on" => Some(true),
            "false" | "0" | "no" | "off" => Some(false),
            _ => None,
        };
        let numero = || {
            let v = p.replace(',', ".").parse::<f32>().ok()?;
            v.is_finite().then_some(v)
        };
        match self.tipo {
            // The dot also takes the name of an effect: that is on.
            Tipo::SiNo(on, _) => si
                .or((on != "true" && !p.is_empty()).then_some(true))
                .map(|x| x as u8 as f32),
            Tipo::Numero(min, max, ..) => numero().or(si.map(|x| if x { max } else { min })),
            Tipo::Lista(l) => l
                .iter()
                .find(|(_, _, w)| w.split('|').any(|w| w == p))
                .map(|x| x.1)
                .or_else(numero)
                .or((si == Some(false)).then_some(0.0))
                .map(|v| l[mas_cerca(l, v)].1),
        }
    }

    /// The word the file takes for a value.
    pub fn palabra(&self, v: f32) -> String {
        match self.tipo {
            Tipo::SiNo(on, off) => if v > 0.5 { on } else { off }.into(),
            // Enough decimals for the finest step (0.01); the ones left over do not show.
            Tipo::Numero(..) => {
                let s = format!("{v:.3}");
                s.trim_end_matches('0').trim_end_matches('.').into()
            }
            Tipo::Lista(l) => {
                let w = l[mas_cerca(l, v)].2;
                w.split('|').next().unwrap_or(w).into()
            }
        }
    }

    /// A value brought to the steps of the bar.
    pub fn ajustar(&self, v: f32) -> f32 {
        match self.tipo {
            Tipo::Numero(min, max, paso, ..) => {
                (((v / paso).round() * paso * 1000.0).round() / 1000.0).clamp(min, max)
            }
            _ => v,
        }
    }

    /// What is shown beside the bar.
    pub fn lectura(&self, v: f32) -> String {
        let Tipo::Numero(_, _, _, dec, unidad) = self.tipo else {
            return String::new();
        };
        if self.es_medida() && v <= 0.0 {
            return t("Sin medir", "Not measured").into();
        }
        let v = if unidad == "%" { v * 100.0 } else { v };
        // No "-0".
        let v = if v.abs() < 0.5 * 0.1f32.powi(dec as i32) {
            0.0
        } else {
            v
        };
        let n = format!("{v:.dec$}");
        let n = if es() { n.replace('.', ",") } else { n };
        match unidad {
            "" => n,
            "°" | "x" => format!("{n}{unidad}"),
            "%" if !es() => format!("{n}%"),
            _ => format!("{n} {unidad}"),
        }
    }

    pub fn elegida(&self, v: f32) -> usize {
        match self.tipo {
            Tipo::Lista(l) => mas_cerca(l, v),
            _ => 0,
        }
    }

    pub fn cambiada(&self, v: f32) -> bool {
        !self.es_medida() && self.palabra(v) != self.palabra(self.fabrica)
    }

    /// Whether it does something with the 3D chosen.
    pub fn sirve(&self, alternos: bool) -> bool {
        match self.con {
            Con::Todo => true,
            Con::Normal => !alternos,
            Con::Alternos => alternos,
        }
    }

    /// Whether what is searched for is in its name, its description or its key.
    pub fn coincide(&self, buscado: &str) -> bool {
        let todo = llano(&format!(
            "{} {} {}",
            t(self.nombre.0, self.nombre.1),
            t(self.texto.0, self.texto.1),
            self.claves[0]
        ));
        llano(buscado).split_whitespace().all(|p| todo.contains(p))
    }
}

fn mas_cerca(l: &[(Texto, f32, &str)], v: f32) -> usize {
    (0..l.len())
        .min_by(|a, b| (l[*a].1 - v).abs().total_cmp(&(l[*b].1 - v).abs()))
        .unwrap_or(0)
}

/// In lower case and without accents, for searching.
fn llano(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// The settings numbered in order, for the window: page, group and setting.
pub fn todas() -> impl Iterator<Item = (usize, &'static Grupo, &'static Opcion)> {
    PAGINAS.iter().enumerate().flat_map(|(i, p)| {
        p.grupos
            .iter()
            .flat_map(move |g| g.opciones.iter().map(move |o| (i, g, o)))
    })
}

const SECCION: Option<&str> = Some("mod");

/// The three files and their text as last read.
#[derive(Default)]
pub struct Archivos {
    gafas: Uno,
    /// `vivr.toml`, only read here.
    juego: Uno,
    /// `settings.toml`. No path until the launcher knows where the game is.
    guardado: Uno,
}

#[derive(Default)]
struct Uno {
    ruta: Option<PathBuf>,
    texto: String,
    fecha: Option<SystemTime>,
}

impl Uno {
    fn abrir(ruta: Option<PathBuf>) -> Uno {
        let texto = ruta
            .as_deref()
            .and_then(|r| std::fs::read(r).ok())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        let fecha = fecha(ruta.as_deref());
        Uno { ruta, texto, fecha }
    }
}

fn fecha(ruta: Option<&Path>) -> Option<SystemTime> {
    std::fs::metadata(ruta?).and_then(|m| m.modified()).ok()
}

/// A file, its text before and its text after.
type Cambio = (PathBuf, String, String);

/// The files as they were and as they were left, to undo a change.
pub struct Deshacer(Vec<Cambio>);

impl Deshacer {
    /// Joins the next change of the same setting, so that both are undone at once: only if nothing else wrote
    /// in between.
    pub fn y(self, despues: Deshacer) -> Deshacer {
        match (self.0.as_slice(), despues.0.as_slice()) {
            ([(r1, antes, medio)], [(r2, medio2, fin)]) if r1 == r2 && medio == medio2 => {
                Deshacer(vec![(r1.clone(), antes.clone(), fin.clone())])
            }
            (_, []) => self,
            _ => despues,
        }
    }
}

impl Archivos {
    /// `juego`: the game's folder, if it is known.
    pub fn abrir(mods: &Path, juego: Option<&Path>) -> Archivos {
        Archivos {
            gafas: Uno::abrir(Some(mods.join("vivr_host.toml"))),
            juego: Uno::abrir(Some(mods.join("vivr.toml"))),
            guardado: Uno::abrir(juego.map(|j| j.join(r"mods/vivr/settings.toml"))),
        }
    }

    /// Whether something else (the in-game menu, an editor) has written any of them since.
    pub fn viejos(&self) -> bool {
        [&self.gafas, &self.juego, &self.guardado]
            .iter()
            .any(|u| fecha(u.ruta.as_deref()) != u.fecha)
    }

    /// Whether the setting can be written: the game mod's need the game's folder.
    pub fn se_puede(&self, o: &Opcion) -> bool {
        o.donde == Donde::Gafas || self.guardado.ruta.is_some()
    }

    /// The value the mod uses.
    pub fn valor(&self, o: &Opcion) -> f32 {
        let en = |u: &Uno, s| archivos::leer(&u.texto, s, o.claves).and_then(|p| o.entender(p));
        match o.donde {
            Donde::Gafas => en(&self.gafas, None),
            Donde::Mod => en(&self.guardado, SECCION).or_else(|| en(&self.juego, SECCION)),
        }
        .unwrap_or(o.si_falta)
    }

    /// Writes the settings to their files, read again just before so as not to lose what the in-game menu saved.
    /// All of them or, if one of the files cannot be written, none.
    pub fn poner(&mut self, valores: &[(&Opcion, f32)]) -> io::Result<Deshacer> {
        let mut cambios = Vec::new();
        for (u, donde, seccion) in [
            (&self.gafas, Donde::Gafas, None),
            (&self.guardado, Donde::Mod, SECCION),
        ] {
            let suyos: Vec<_> = valores.iter().filter(|(o, _)| o.donde == donde).collect();
            let Some(ruta) = u.ruta.clone().filter(|_| !suyos.is_empty()) else {
                continue;
            };
            let antes = archivos::texto_de(&ruta)?;
            let despues = suyos.iter().fold(antes.clone(), |x, (o, v)| {
                archivos::poner(&x, seccion, o.claves, &o.palabra(*v))
            });
            if despues != antes {
                cambios.push((ruta, antes, despues));
            }
        }
        let r = escribir_todos(&cambios);
        self.releer();
        r.map(|()| Deshacer(cambios))
    }

    /// Back to how the files were, unless something else has written them since. All of them or none.
    pub fn deshacer(&mut self, d: Deshacer) -> io::Result<()> {
        for (ruta, _, despues) in &d.0 {
            if archivos::texto_de(ruta)? != *despues {
                return Err(io::Error::other(t(
                    "el archivo ha cambiado después",
                    "the file has changed since",
                )));
            }
        }
        let vuelta: Vec<Cambio> = d.0.into_iter().map(|(r, a, b)| (r, b, a)).collect();
        let r = escribir_todos(&vuelta);
        self.releer();
        r
    }

    fn releer(&mut self) {
        for u in [&mut self.gafas, &mut self.guardado] {
            *u = Uno::abrir(u.ruta.take());
        }
    }
}

fn escribir_todos(cambios: &[Cambio]) -> io::Result<()> {
    for (i, (ruta, _, despues)) in cambios.iter().enumerate() {
        let r = ruta
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| archivos::copia(ruta))
            .and_then(|()| archivos::guardar(ruta, despues));
        if r.is_err() {
            for (ruta, antes, _) in &cambios[..i] {
                let _ = archivos::guardar(ruta, antes);
            }
            return r;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST_RS: &str = include_str!("../../vivr_host/src/config.rs");
    const HOST_TOML: &str = include_str!("../../vivr_host/vivr_host.toml");
    const MOD_TOML: &str = include_str!("../../vivr/vivr.toml");

    fn buscar(clave: &str) -> &'static Opcion {
        todas().find(|x| x.2.clave() == clave).unwrap().2
    }

    fn fuente_del_mod() -> String {
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../vivr/src");
        ["lib.rs", "vrmenu.rs"]
            .iter()
            .map(|f| std::fs::read_to_string(d.join(f)).unwrap())
            .collect()
    }

    /// Every key and other name is one the mod reads, and none is twice.
    #[test]
    fn las_claves_existen_en_el_mod() {
        let del_mod = fuente_del_mod();
        let mut vistas = Vec::new();
        for (_, _, o) in todas() {
            for c in o.claves {
                let fuente = if o.donde == Donde::Gafas {
                    HOST_RS
                } else {
                    &del_mod
                };
                assert!(fuente.contains(&format!("\"{c}\"")), "{c}");
                assert!(!vistas.contains(c), "{c} twice");
                vistas.push(c);
            }
        }
    }

    /// "Reset" goes to what the files that come with the mod say, or to the code's value.
    #[test]
    fn lo_de_fabrica_es_lo_que_trae_el_mod() {
        for (_, _, o) in todas() {
            let (toml, s) = match o.donde {
                Donde::Gafas => (HOST_TOML, None),
                Donde::Mod => (MOD_TOML, SECCION),
            };
            let trae = archivos::leer(toml, s, o.claves)
                .map(|p| {
                    o.entender(p)
                        .unwrap_or_else(|| panic!("{}: {p}", o.clave()))
                })
                .unwrap_or(o.si_falta);
            assert_eq!(o.palabra(trae), o.palabra(o.fabrica), "{}", o.clave());
        }
    }

    /// The key of the headset's gamepad is a secret: never one of the settings shown.
    #[test]
    fn la_clave_del_mando_no_se_muestra() {
        assert!(todas().all(|(_, _, o)| !o.claves.contains(&"net_pad_key")));
    }

    /// And without the files, to the defaults in the code.
    #[test]
    fn lo_que_falta_es_lo_del_codigo() {
        let codigo = &HOST_RS[HOST_RS.find("const DEFAULT").unwrap()..];
        let del_mod = fuente_del_mod();
        for (_, _, o) in todas() {
            let c = o.clave();
            let dice = if o.donde == Donde::Gafas {
                let i = codigo
                    .find(&format!(" {c}: "))
                    .unwrap_or_else(|| panic!("{c}"));
                codigo[i + c.len() + 3..]
                    .split(',')
                    .next()
                    .unwrap()
                    .trim()
                    .to_string()
            } else {
                // `bool_setting(m, "key", default)`; the others are named constants or have tests of their own.
                let Some((_, r)) = del_mod.split_once(&format!("bool_setting(m, \"{c}\", ")) else {
                    continue;
                };
                r.split(')').next().unwrap().to_string()
            };
            let v = match dice.as_str() {
                "true" => 1.0,
                "false" => 0.0,
                "MoveDir::Hand" => 1.0,
                "Mode::Auto" | "CenterFollow::Off" | "MoveBetween::Off" => 0.0,
                n => n.parse::<f32>().unwrap_or_else(|_| panic!("{c}: {n}")),
            };
            assert_eq!(o.palabra(v), o.palabra(o.si_falta), "{c}");
        }
    }

    /// What is written is read back the same, at both ends and in the middle.
    #[test]
    fn ida_y_vuelta() {
        for (_, _, o) in todas() {
            let valores: Vec<f32> = match o.tipo {
                Tipo::SiNo(..) => vec![0.0, 1.0],
                Tipo::Numero(a, b, ..) => vec![a, b, o.ajustar((a + b) / 2.0), o.fabrica],
                Tipo::Lista(l) => l.iter().map(|x| x.1).collect(),
            };
            for v in valores {
                let leido = o.entender(&o.palabra(v)).unwrap();
                assert!((leido - v).abs() < 1e-3, "{}: {v} -> {leido}", o.clave());
            }
        }
    }

    #[test]
    fn se_entiende_y_se_muestra() {
        assert_eq!(buscar("vibration").entender("true"), Some(1.0));
        // The in-game menu writes it in Spanish.
        assert_eq!(buscar("mode").entender("pantalla"), Some(1.0));
        assert_eq!(buscar("mode").palabra(1.0), "screen");
        assert_eq!(buscar("camera").entender("tercera"), Some(1.0));
        assert_eq!(buscar("control_mode").palabra(1.0), "gamepad");
        // A port is written whole, and rumble may be a word or how strong.
        let puerto = buscar("net_pad_port");
        assert_eq!(puerto.palabra(puerto.ajustar(28771.0)), "28771");
        assert_eq!(puerto.palabra(puerto.ajustar(65535.0)), "65535");
        assert_eq!(buscar("net_pad_rumble").entender("false"), Some(0.0));
        assert_eq!(buscar("fps_lock").entender("half"), Some(2.0));
        assert_eq!(buscar("aim_dot").entender("0x1234"), Some(1.0));
        assert_eq!(buscar("sharp").entender("whatever"), None);
        assert_eq!(buscar("ui_height").ajustar(-0.2512), -0.26);
        assert_eq!(buscar("ui_height").palabra(-0.24), "-0.24");
        assert_eq!(buscar("turn_angle").palabra(45.0), "45");
        assert!(buscar("sharpen").lectura(0.3).starts_with("30"));
        assert!(!buscar("ui_height").lectura(-0.001).starts_with('-'));
        assert!(llano("MUÑECA, ángulo").contains("muneca, angulo"));
        assert!(buscar("ui_wrist").coincide("radar"));
        assert!(!buscar("player_height").cambiada(1.87));
    }

    #[test]
    fn lo_guardado_en_el_juego_manda() {
        let d = std::env::temp_dir().join(format!("gta6vr-opciones-{}", std::process::id()));
        let (mods, juego) = (d.join("mods"), d.join("juego"));
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::create_dir_all(juego.join("mods/vivr")).unwrap();
        let guardado = juego.join("mods/vivr/settings.toml");
        std::fs::write(mods.join("vivr_host.toml"), "panel_hud = false # x\n").unwrap();
        std::fs::write(
            mods.join("vivr.toml"),
            "[mod]\nsnap_turn = 0\nseated = true\n",
        )
        .unwrap();
        std::fs::write(&guardado, "# menu\n[mod]\nsnap_turn = \"30\"\n").unwrap();
        let (giro, sentado, panel) = (buscar("snap_turn"), buscar("seated"), buscar("ui_panel"));

        // Without the game's folder, the mod's own cannot be written.
        let sin = Archivos::abrir(&mods, None);
        assert!(!sin.se_puede(giro) && sin.se_puede(panel));

        let mut a = Archivos::abrir(&mods, Some(&juego));
        assert_eq!(
            (a.valor(giro), a.valor(sentado), a.valor(panel)),
            (30.0, 1.0, 0.0)
        );
        let deshacer = a
            .poner(&[(giro, 45.0), (sentado, 0.0), (panel, 1.0)])
            .unwrap();
        assert_eq!(
            (a.valor(giro), a.valor(sentado), a.valor(panel)),
            (45.0, 0.0, 1.0)
        );
        assert!(!a.viejos());
        assert_eq!(
            std::fs::read_to_string(&guardado).unwrap(),
            "# menu\n[mod]\nsnap_turn = 45\nseated = false\n"
        );
        assert_eq!(
            std::fs::read_to_string(mods.join("vivr_host.toml")).unwrap(),
            "panel_hud = true  # x\n"
        );
        // The first change keeps the files as they were.
        assert!(juego
            .join("mods/vivr/settings.toml.antes-launcher")
            .is_file());
        a.deshacer(deshacer).unwrap();
        assert_eq!(
            (a.valor(giro), a.valor(sentado), a.valor(panel)),
            (30.0, 1.0, 0.0)
        );

        // Two changes of the same setting are undone together.
        let uno = a.poner(&[(giro, 45.0)]).unwrap();
        let dos = a.poner(&[(giro, 60.0)]).unwrap();
        a.deshacer(uno.y(dos)).unwrap();
        assert_eq!(a.valor(giro), 30.0);

        // If one of the files cannot be undone, neither is the other.
        let deshacer = a.poner(&[(giro, 90.0), (panel, 1.0)]).unwrap();
        std::fs::write(&guardado, "[mod]\nsnap_turn = 15\n").unwrap();
        assert!(a.deshacer(deshacer).is_err());
        assert_eq!(Archivos::abrir(&mods, None).valor(panel), 1.0);

        // Nor is one written if the other cannot be (here, a file where its folder should be).
        let roto = d.join("roto");
        std::fs::create_dir_all(roto.join("mods")).unwrap();
        std::fs::write(roto.join("mods/vivr"), "").unwrap();
        let mut b = Archivos::abrir(&mods, Some(&roto));
        assert!(b.poner(&[(giro, 90.0), (panel, 0.0)]).is_err());
        assert_eq!(b.valor(panel), 1.0);

        // Not over what someone else wrote after.
        let deshacer = a.poner(&[(giro, 90.0)]).unwrap();
        std::fs::write(&guardado, "[mod]\nsnap_turn = 15\n").unwrap();
        assert!(a.deshacer(deshacer).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
