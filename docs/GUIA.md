# Guía para jugar a GTA VI en VR

*[English](GUIDE.md)*

Cómo activar la VR, ajustarla y jugar con unas Steam Frame de Valve conectadas al PC por Steam Link y SteamVR. Para compilar e instalar el mod, mira el [README](../README.md#install) (en inglés).

Esta guía empezó siendo la del mod original, que está escrita para los mandos de Quest y Virtual Desktop. Aquí van primero los mandos de Steam Frame, y la disposición del original para los mandos Touch de Quest tiene [su propio apartado](#disposición-de-los-touch-de-quest). Lo que se ha probado con unas Steam Frame puestas, y lo que solo se ha compilado, está en el apartado [Status](../README.md#status) del README; el resto de esta guía cuenta lo que hace el mod, no que se haya vuelto a probar con unas Steam Frame.

<img src="guide/es/start.svg" alt="Cuatro pasos: conecta las gafas, abre el juego con GTA6-VR.exe, activa la VR con Num 0 y recentra con Num 5. El dibujo dice Virtual Desktop en el primer paso" width="900">

*El dibujo es del mod original y dice Virtual Desktop en el primer paso. Con unas Steam Frame ese paso es Steam Link: primero conecta las gafas y después abre el juego.*

**En esta guía:** [Antes de empezar](#antes-de-empezar) · [El lanzador](#el-lanzador-vodka) · [Activar la VR](#activar-la-vr) · [Mandos de Steam Frame](#mandos-de-steam-frame) · [Con un mando](#jugar-con-un-mando) · [Armas](#armas) · [Lanzar y coger cosas](#lanzar-y-coger-cosas) · [Puertas](#puertas) · [Coche y moto](#en-coche-y-en-moto) · [Tercera persona](#tercera-persona) · [En el aire](#en-el-aire) · [Escaleras](#escaleras) · [Teléfono y comida](#teléfono-comida-y-agua) · [Tu cuerpo](#tu-cuerpo-en-la-habitación) · [Teclado](#teclado-con-bloq-num) · [Menú VR](#el-menú-vr) · [Archivos de ajustes](#archivos-de-ajustes) · [Touch de Quest](#disposición-de-los-touch-de-quest) · [Fallos conocidos](#fallos-conocidos) · [Si algo va mal](#si-algo-va-mal)

## Antes de empezar

- **El mod:** los tres DLL y sus archivos de ajustes están en la carpeta de mods del emulador, como dice el [README](../README.md#install).
- **Ajustes del emulador (F10):** generación de fotogramas **apagada**. Los fotogramas generados no llevan la postura de la cabeza y hacen temblar la imagen. HDR **apagado** también; en VODKA y Vodka Continued el mod ya abre el juego sin HDR él solo (`hdr_off` en `vivr_host.toml`). No uses en VR la vista en primera persona del propio larp (F7).
- **Gafas:** póntelas y conéctalas al PC con Steam Link **antes** de abrir el juego. SteamVR tiene que ser el runtime de OpenXR activo (se pone en los ajustes de SteamVR).
- **Teclado:** Bloq Num **encendido**. Las teclas del mod están en el teclado numérico. Se puede jugar sin teclado: activar la VR, recentrar y los ajustes están en el menú VR, que se abre con los mandos. Además, cada tecla se puede cambiar en una sección `[keys]` de `vivr.toml` y `vivr_hud.toml`, por ejemplo `toggle = "Ctrl+Alt+V"` y `recenter = "Ctrl+Alt+R"`.
- **Ropa:** si se dibuja el cuerpo (menú VR > **Settings** > **Body** > **Body shown**), de momento se ve mejor una camiseta de manga corta (una manga larga puede estirarse un momento).

## El lanzador (VODKA)

`GTA6-VR.exe` es opcional. Abre el juego con lo que necesita la VR, sin cambiar nada en VODKA salvo el DLSS 5 (abajo). Vale para `vodka.exe` y para `vodka-continued.exe`. Sale en español si tu Windows está en español. Se compila con `cargo build --release` en `launcher/`. Lee los DLL y los ajustes de una carpeta `mods` que tenga al lado, así que no se copia nada en el emulador.

<img src="launcher.png" alt="El lanzador: comprobaciones, calidad de imagen, modo 3D y el botón de jugar en VR. En esta imagen la línea de las gafas dice Virtual Desktop" width="640">

*La imagen es del mod original y está en inglés. Su línea de las gafas (Headset) dice el runtime de OpenXR activo: ahí Virtual Desktop, con este montaje SteamVR.*

- **Verde, amarillo, rojo:** listo, se puede jugar pero falta algo, o hay algo que arreglar antes.
- **Imagen (DLSS):** a qué tamaño dibuja el juego antes de que el DLSS lo amplíe. Lo recomendado es «Equilibrado».
- **Perfil:** «Máximo detalle» deja la imagen como la tengas; «Fluido» hace que esa partida en VR se dibuje a 2880x1920 en vez de a 3840x2160. Son unos fotogramas más por segundo a cambio de un poco menos de definición en las hojas y lo lejano. No cambia tu juego sin gafas.
- **3D normal:** una imagen para los dos ojos, con la profundidad calculada a partir de ella.
- **3D de ojos alternos (experimental):** el juego dibuja un ojo cada vez y la profundidad es más real. Va más fluido con el complemento de PureDark: pulsa **Descargar PureDark** (9 MB, de la página de GitHub de su autor). Lo elegido se aplica cada vez que pulsas Jugar.
- **Otros mods:** carga también los mods de la carpeta `mods` del propio VODKA. Antes quita de ella los archivos `vivr` antiguos.
- **DLSS 5:** si lo tienes encendido en VODKA, el lanzador lo apaga solo para esa partida en VR. Vuelve a encender el ajuste en cuanto el juego lo ha leído, y si algo se cierra de golpe antes, lo hace al abrir otra vez el lanzador. Para dejarlo encendido también en VR, pon `"dlss5": true` en `gta6-vr.json` con el lanzador cerrado.

### Los ajustes en el lanzador

En la lista de la izquierda hay una página para cada parte del mod: Imagen, HUD y radar, Mandos, Cuerpo y vista, Armas, Mundo y vehículos, y Avanzado. También puedes escribir una palabra en **Buscar un ajuste**. La cámara a pie está en Cuerpo y vista, la de los vehículos en Mundo y vehículos, y el tipo de controles y el mando emparejado con las gafas en Mandos. La clave secreta de ese mando no sale ahí: la escribes tú en `vivr_host.toml`.

<img src="launcher-settings.png" alt="La página de armas del lanzador, con interruptores, barras y opciones" width="640">

*La imagen está en inglés.*

- **Se guardan solos**, en los mismos archivos que usa el menú VR del juego: los dos enseñan los mismos valores.
- **La flecha junto a un ajuste** vuelve al valor que trae el mod. **Restablecer esta página** lo hace con toda la página, menos tu altura y el largo del brazo. **Deshacer**, abajo, quita el último cambio.
- **Con el juego abierto**, los de imagen y HUD cambian al momento. Los que el juego solo lee al arrancar quedan bloqueados hasta que lo cierres.
- La primera vez que cambia un archivo, guarda una copia como `<archivo>.antes-launcher`.

## Activar la VR

1. Abre el juego: con el lanzador, con `scripts\play_vr_vodka.cmd` (VODKA y Vodka Continued; antes define `VODKA_DIR` y `GTA6_DIR`) o `scripts\play_vr_larp.cmd` (larp; `LARP_DIR` y `GTA6_DIR`), o desde el emulador como siempre. En las gafas primero lo verás en una pantalla plana grande.
2. Cuando ya puedas moverte (sin menús ni escenas), mantén **los dos sticks apretados medio segundo** para abrir el menú VR y elige **VR on**. Con el teclado: **Num 0**. Desde ese momento la vista es tu cabeza.
3. Ponte como vayas a jugar, de pie o sentado, mira al frente y elige **Recenter** en el menú (con el teclado: **Num 5**).
4. La primera vez, calibra tu cuerpo: menú VR > **Settings** > **Body** > **Calibrate**. Ponte recto con los brazos en cruz (una T), pulsa **A** y quédate quieto hasta que el mensaje diga que está calibrado. Así se miden tu altura y el largo de tus brazos, para que el cuerpo y las manos te cuadren. Si los brazos siguen cortos o largos, mide desde la punta del hombro hasta la muñeca y ponlo en **Arm length**, en la misma página (se aplica al momento).

<img src="guide/es/calibrate.svg" alt="Calibrar: de pie con los brazos en cruz, pulsa A y quédate quieto 4 segundos" width="900">

En las escenas estás dentro, en 3D: las ves desde donde se graban, miras alrededor con la cabeza y cada plano nuevo empieza delante de ti. Si las prefieres en la pantalla plana, apaga **Settings** > **HUD and screens** > **Scenes in 3D**. En las llamadas, en las tiendas y con otras cámaras del guion se vuelve solo a la pantalla plana, y después regresa la VR.

## Los mandos

### Mandos de Steam Frame

<img src="guide/frame-controllers.svg" alt="Los mandos de Steam Frame: cada botón es el del mando de Xbox con su mismo nombre, y los agarres son tus manos" width="760">

*El dibujo está en inglés.*

El mod pide a SteamVR la disposición propia de los mandos de Steam Frame (`XR_VALVE_frame_controller_interaction`) y se los da al juego como un mando de Xbox. Cada control es el del mando con su mismo nombre, y el mod no cambia ninguno. Los agarres nunca son un botón: son tus manos.

| Mando de Steam Frame | En el juego |
|----------------------|-------------|
| Stick izquierdo | Andar (hacia donde miras; de lado y hacia atrás andas sin girarte). Con `move_dir = "hand"` en `vivr_host.toml`: hacia donde apunta la mano izquierda |
| Apretar el stick izquierdo | L3 |
| Stick derecho | Girar (suave, o a saltos si lo pones en el menú). Hacia atrás: media vuelta (menú VR > **On foot** > **Look back**) |
| Apretar el stick derecho | R3, mientras lo tengas apretado |
| Gatillo izquierdo | Apuntar (LT) |
| Gatillo derecho | Disparar (RT) |
| Botón superior izquierdo | LB. Mantenido: la rueda de armas |
| Botón superior derecho | RB: cubrirse y salir de la cobertura; comer, beber y bucear cuando el juego lo permite |
| A, B, X, Y (todos en la mano derecha) | A, B, X, Y del mando |
| Cruceta (mano izquierda) | Cruceta. Arriba: teléfono. Abajo, un toque: el radar y las barras; mantenida: los marcadores del juego en el mundo. También mueve el menú VR |
| Botón Vista (mano izquierda) | Vista / Atrás (mapa) |
| Botón Menú (mano derecha) | Start (menú de pausa) |
| Botones superiores, en el menú de pausa | Pestaña anterior / siguiente |
| **Los dos sticks apretados medio segundo** | **Menú VR** |
| Agarres | Tus manos |

Tus manos son las del personaje: los brazos y los dedos siguen a los mandos, y el arma dispara hacia donde apunta en tu mano. Con un agarre sacas y guardas las armas en las fundas, coges un cargador del cinturón y comida del pecho, coges cosas y las lanzas, mueves puertas, subes escaleras y sujetas el volante. Los apartados de abajo cuentan cómo.

**La rueda de armas:** mantén el botón superior izquierdo y señala lo que quieras con el stick derecho; el botón superior derecho cambia entre armas y artículos. Suelta el botón superior izquierdo para quedártelo. La rueda se abre sobre la vista en 3D, en el panel del juego; si prefieres verla en pantalla plana, apaga menú VR > **Settings** > **Advanced** > **Weapon wheel in 3D**.

**Los marcadores:** con la cruceta mantenida hacia abajo, cada marcador del juego sale encima de su sitio. Mira uno para ver sus datos. Fijarlo como destino es el R3 del juego (aprieta el stick derecho), y Vista lo enseña en el mapa. Con `markers_in_world = false` en `vivr_host.toml` los marcadores vuelven al panel.

**B y el tiempo bala:** aquí B es la B del propio juego, que agacha al personaje; también puedes agacharte tú de verdad. El tiempo bala es el L3+R3 del propio juego: los dos sticks apretados. Si los mantienes medio segundo, se abre el menú VR.

`vivr_host.log` dice `headset: the Steam Frame controllers' own layout is in use` y `pad: the Steam Frame layout: ...` cuando esta disposición está en uso. Con `frame_controller = false` en `vivr_host.toml` no se pide a SteamVR: los mandos de las Frame llegan entonces al mod como si fueran los Touch de Quest, con la [disposición de los Touch de Quest](#disposición-de-los-touch-de-quest).

### Jugar con un mando

En menú VR > **Controls** eliges cómo juegas:

- **Motion** (de fábrica): con las manos, como cuenta el resto de esta guía.
- **Gamepad:** con los botones del propio juego, en los mandos de Steam Frame usados como un mando normal o en uno de verdad. Todos los gestos de las manos quedan apagados (fundas, recarga, lanzar, puertas, volante...) y se apunta con el stick derecho; un punto enseña dónde. La vista sigue a tu cabeza. Tus ajustes de gestos se conservan para cuando vuelvas a **Motion**.

A pie, con **Gamepad** se anda, se corre y se gira igual que con **Motion**: el stick va hacia donde miras. Una opción lo cambia (menú VR > **On foot** > **Look while running**, apagada de fábrica):

- **Corriendo:** mientras mantienes el stick izquierdo puedes mirar alrededor y seguir corriendo en la misma dirección. El stick derecho curva el camino.
- **Parado:** el cuerpo gira rápido hacia donde miras, y al volver a empujar el stick vas hacia allí.

*El giro rápido y la mirada libre de momento solo están compilados: aún no se han probado con unas gafas.*

**Body follows view** (menú VR > **On foot**; de fábrica, encendida con **Gamepad**, donde se probó con unas gafas y gustó más, y apagada con **Motion**; **On** u **Off** la fijan para los dos) mantiene el cuerpo hacia donde miras al andar sin arma, igual que con un arma en la mano, y así vas hacia allí desde el primer momento; al esprintar manda el juego.

**Un mando emparejado con las gafas:** Steam Link no lo pasa al PC durante la VR. Un pequeño programa en las Steam Frame lo envía por la red de tu casa y trae de vuelta la vibración del juego. [Su página](../tools/headset_pad/README.md) (en inglés) cuenta cómo prepararlo. En el PC, en `vivr_host.toml`: `net_pad = true`, y en `net_pad_key` la clave que enseñan las gafas. Esa clave es secreta: quítala antes de dar el archivo a nadie. `net_pad_rumble` es la fuerza de la vibración (de 0 a 1). *Probado con un 8BitDo SN30 Pro+: funcionan todos los botones, sticks y gatillos, y también la prueba de vibración del programa. La vibración del propio juego está por confirmar.*

### Armas

<img src="guide/es/holsters.svg" alt="Dónde están las armas: largas en los hombros, pistolas en las caderas, el resto en el pecho" width="900">

- **Sacar un arma:** lleva la mano a donde se lleva el arma y aprieta el agarre: las pistolas en las caderas (la primera a la derecha, la segunda a la izquierda), las armas largas en los hombros y el resto (cuerpo a cuerpo, arrojadizas) en el pecho. El mando vibra cuando la mano está en una funda. La cadera derecha es solo para la mano derecha. Con `holster = false` en `vivr.toml` se apagan las fundas: entonces sacas las armas con la rueda de armas.
- **Guardarla:** llévala a su sitio, o a uno vacío, y aprieta el agarre.

<img src="guide/es/two-hands.svg" alt="Sujetar un arma con las dos manos" width="900">

- **Dos manos:** acerca la mano izquierda al arma (bajo el cañón en un fusil, junto a la mano derecha en una pistola). Se agarra sola y se suelta al apartarla (menú VR > **Settings** > **Weapons** > **Two-handed weapons**).

<img src="guide/two-hands-photo.jpg" alt="Una pistola sujeta con las dos manos en el juego" width="640">

<img src="guide/es/reload.svg" alt="Recargar a mano" width="900">

- **Recargar a mano:** baja la mano izquierda al cinturón y cierra el agarre para coger un cargador. Mantenlo cerrado y llévalo al arma. Si abres la mano por el camino, lo sueltas. Un anillo te enseña dónde ir: ámbar es «ve ahí» y verde es «ya estás» (menú VR > **Settings** > **Controllers** > **Guide lights**). A pie el juego ya no recarga por ti. Si lo prefieres como antes, apaga menú VR > **Settings** > **Weapons** > **Reloading** > **Reload only by hand**. En un vehículo recarga el juego, como siempre.
- **Cada arma a su manera** (menú VR > **Settings** > **Weapons** > **Reloading**; el cargador que cae es `mag_drops` en `vivr.toml`):
  - El cargador vacío cae solo. Para soltar uno a medias, pulsa **X** y coge otro del cinturón.
  - **Pistola** cargada desde vacía: tira de la corredera hacia atrás con la mano izquierda.
  - **Fusil o subfusil** cargado desde vacío: tira de su palanca hacia atrás con la mano izquierda.
  - **Escopeta de bombeo:** después de cada tiro, lleva la bomba atrás y adelante con la mano izquierda.
  - **Escopetas y revólveres:** los cartuchos entran de uno en uno.
  - **Escopeta de dos cañones:** con la mano izquierda en los cañones, cierra el agarre y tira rápido hacia abajo para abrirla. Mete los cartuchos con ella abierta y sube los cañones desde abajo para cerrarla. Abierta no dispara. **X** también la abre y la cierra.
- **Culata virtual:** un arma larga sujeta con las dos manos tiembla menos, como con la culata en el hombro. En menú VR > **Settings** > **Weapons** > **Virtual stock** eliges cuánto (de fábrica, **Medium**) o la apagas.
- **Balas rectas:** las balas van justo a donde apunta el arma, sin dispersión. Se cambia con `no_spread` en `vivr.toml` o en el lanzador: 1 deja abrirse los perdigones de las escopetas y 0 deja todo como en el juego.
- **Mira telescópica:** con un rifle de francotirador, llévalo al ojo y mira a lo largo de él. Verás por la mira, y la bala va a donde está la cruz. Baja el rifle para salir. El aumento va de 2 a 10 en menú VR > **Settings** > **Weapons** > **Aiming** > **Scope zoom**, y se apaga en **Rifle scope**.
- **Puños:** a pie y sin armas, mantén un gatillo para cerrar esa mano y muévela rápido para dar un puñetazo (se apaga con `fists = false` en `vivr.toml`). El gatillo izquierdo solo sigue sirviendo para hablar, saquear y fijar un blanco.
- **Cuchillos y bates:** mantén el gatillo derecho y da el golpe moviendo rápido el brazo. Se apaga en menú VR > **Settings** > **Hands** > **Knives and bats**, y entonces ataca el gatillo.
- **Si un arma queda mal en tu mano:** cógela, abre el menú y entra en **Settings** > **Weapons** > **Weapon in hand**. Puedes moverla (adelante, arriba, a la derecha), girarla (la boca hacia arriba o hacia un lado) e inclinarla, y ves cómo cambia. Cada arma guarda lo suyo, también al cerrar el juego. **Back to normal** la deja como estaba.
- **Punto de mira:** Ctrl + Num 0 enseña u oculta un punto donde dará la bala (también en menú VR > **Settings** > **Weapons** > **Aiming** > **Aim dot**).

### Lanzar y coger cosas

<img src="guide/es/throw.svg" alt="Lanzar con el brazo" width="900">

- **Granadas y botellas:** mantén el gatillo, mueve el brazo y suéltalo: salen hacia donde las lanzas. Si sueltas el gatillo con la mano quieta, el juego lanza como siempre (menú VR > **Settings** > **Hands** > **Throw by hand**).

<img src="guide/es/pick-up.svg" alt="Coger cosas" width="900">

- **Cosas sueltas:** acerca una mano vacía a algo pequeño. Si el mando vibra, cierra el agarre para cogerlo; da impulso y suelta para lanzarlo (menú VR > **Settings** > **Hands** > **Pick things up**).

### Puertas

- **Con la mano:** pon la mano vacía en la puerta, cierra el agarre cuando vibre el mando y tira o empuja: la puerta sigue a tu mano. También puedes empujarla con la mano abierta (menú VR > **Settings** > **Hands** > **Doors by hand**).
- Las cerradas con llave no se abren. Andar contra una puerta la sigue abriendo, como siempre.

### En coche y en moto

<img src="guide/car-photo.jpg" alt="La vista desde el asiento del conductor" width="640">

- La vista es la cabina del coche; inclínate para mirar por la ventanilla.
- **Dónde te sientas:** si miras por la parte de arriba del parabrisas, baja menú VR > **Vehicles** > **Seat height** y recentra. **Seat forward** lleva tus ojos adelante o atrás.
- **Al subir:** la vista va al asiento con un solo movimiento tranquilo y espera allí, sin seguir la cabeza del personaje (`veh_calm_entry = false` en `vivr.toml`: como antes). *De momento solo está compilado: aún no se ha probado con unas gafas.*
- **Subir visto desde atrás:** menú VR > **Vehicles** > **Outside views** > **Getting in view** > **Third person** muestra al personaje subir (y hacer el puente) desde atrás, ya desde la puerta, y te sienta cuando el personaje se queda quieto; al bajar, igual. **Get out facing out**, en la misma página, deja la bajada de un coche en primera persona, con la vista girada hacia fuera del coche. *El arranque desde la puerta y **Get out facing out** solo están compilados: aún no se han probado con unas gafas.*
- **Carreteras con baches:** las sacudidas rápidas del vehículo no llegan a tu vista; menú VR > **Vehicles** > **Steady ride** dice cuánto (Off, Low, Medium, High). *De momento solo está compilado: aún no se ha probado con unas gafas.*
- **Al subir no ves la espalda ni el cuello del personaje:** su torso no se dibuja hasta que tu vista y su cabeza vuelven a coincidir (menú VR > **Vehicles** > **Body and steering** > **Hide torso on entry**). *De momento solo está compilado: aún no se ha probado con unas gafas.*
- **Si el personaje se echa adelante solo y te tapa la vista:** menú VR > **Vehicles** > **Body and steering** > **Hide torso on lean** deja de dibujar su torso mientras tanto. *De momento solo está compilado: aún no se ha probado con unas gafas.*
- **Tras un choque fuerte** la cámara lenta del juego se ve en la pantalla plana, y después vuelves a la primera persona. Para quedarte en primera persona, apaga menú VR > **Vehicles** > **Outside views** > **Crash cinematic**. Tu propio tiempo bala se queda en VR.
- **El mando conduce tal cual:** el gatillo derecho acelera, el izquierdo frena y el stick izquierdo gira. Para subir y bajar se usa el botón de siempre del juego.
- **Volante con las manos:** pon una mano donde está el volante y cierra su agarre. Gírala como si giraras el volante. Con una basta, y puedes ir cambiando de mano: mientras una lo sujete, el volante sigue girado. Gira el que más empuje de los dos, el stick izquierdo o el volante (menú VR > **Vehicles** > **Body and steering** > **Steer by hand**). *Con los mandos de Steam Frame, de momento solo está compilado: aún no se ha probado con unas gafas.*
- **El agarre izquierdo** coge el volante si esa mano está en el volante de un coche, y la pistola en cualquier otro sitio, por ejemplo junto a la ventanilla o levantada para apuntar. Si quieres el agarre izquierdo solo para la pistola, apaga menú VR > **Vehicles** > **Body and steering** > **Both hands on wheel**. En moto y en barco solo gira la mano derecha.
- **La pistola** se queda en la mano izquierda al soltar el agarre: apunta con ella. En un vehículo el juego dispara con RB, el botón superior derecho. La pistola se guarda cuando esa mano coge el volante, si sueltas el agarre con la mano en el regazo o tras unos 15 a 20 segundos sin usarla (`veh_gun_stays = false` en `vivr.toml`: nada más soltar).
- **Mirar atrás:** mantén el stick derecho hacia atrás y ves lo que tienes detrás; al soltarlo vuelves a mirar al frente (menú VR > **On foot** > **Look back**).
- **En moto:** echa el cuerpo hacia atrás para levantar la rueda de delante (menú VR > **Vehicles** > **Body and steering** > **Lean on the bike**).
- **Los bordes de postes y gente parpadean** con la profundidad 3D: prueba `stereo_smooth = 3` en
  `vivr_host.toml` («Bordes tranquilos» en el lanzador; en pruebas).
- **La lluvia y la suciedad del cristal** pueden verse rotas con la profundidad 3D. Menú VR > **Settings** > **Advanced** > **Flat far scenery** enseña lo que está más lejos de esos metros como un solo fondo plano (0 = apagado; el menú propone 6). *De momento solo está compilado: aún no se ha probado con unas gafas.*

Los demás botones son los del propio juego, en cualquier vehículo de tierra o agua:

| Botón | Qué hace |
|---|---|
| Y | Bajar |
| A | Freno de mano |
| B | Luces; mantenido, agacharse |
| X | Golpear; en coche, abre la puerta de golpe |
| Apretar el stick izquierdo | Bocina, o nitro si lo lleva |
| Cruceta a la izquierda o a la derecha | Intermitentes |
| Cruceta mantenida a la izquierda | Menú del vehículo |
| Cruceta mantenida a la derecha | Menú de compañeros |
| Cruceta hacia abajo | Un toque, el radar; mantenida, los marcadores |

### Tercera persona

La tercera persona te enseña el juego desde atrás, y sigues mirando alrededor con la cabeza. Menú VR > **On foot** > **Camera on foot** y menú VR > **Vehicles** > **Camera in vehicles** son dos ajustes aparte: puedes tener uno sin el otro.

- **A pie** ves al personaje entero. El stick derecho lleva la vista a su alrededor.
- **En un vehículo** la vista gira con él y se mantiene nivelada. Con el stick derecho hacia atrás lo ves desde delante.
- **La distancia y la altura** tienen sus filas en la misma página para cada uno; a pie, también cuánto a un lado.
- Juegas con los botones: tus manos no hacen nada. En un vehículo, un agarre cerrado donde estaría el volante sigue girando; si te molesta, apaga **Steer by hand**.
- Las paredes aún no paran la vista: las atraviesa.

### En el aire

- **Aviones y helicópteros:** el gatillo derecho da potencia y el izquierdo la quita. El stick izquierdo pilota, X y B giran. Aprieta el stick izquierdo para el tren de aterrizaje y mantén el derecho hacia atrás para mirar atrás.
- **Disparar:** solo se puede desde aeronaves armadas, y empiezan sin arma elegida. Mantén el botón superior izquierdo, señala un arma con el stick derecho y suéltalo. Se dispara con el botón superior derecho.
- **Paracaídas:** A lo abre mientras caes. Cada gatillo es el freno de su lado, y la vista gira contigo (menú VR > **Vehicles** > **Body and steering** > **Turn with the chute**). Para disparar, mantén el gatillo izquierdo y pulsa el botón superior derecho: una bala cada vez.

### Escaleras

<img src="guide/es/ladder.svg" alt="Subir una escalera" width="900">

- Camina de frente hacia la escalera para agarrarte. Después cierra un agarre y tira hacia abajo para subir, una mano tras otra, o usa el stick izquierdo (menú VR > **Settings** > **Hands** > **Climb by hand**).

### Teléfono, comida y agua

- **Teléfono:** pulsa la cruceta hacia arriba para sacarlo. Después te mueves por él con la cruceta, **A** elige y **B** vuelve atrás.
- **Comer, beber y bucear** son el RB del juego: el botón superior derecho, cuando el juego lo permite.
- **Comida del pecho** (menú VR > **Settings** > **Hands** > **Food from chest**): cierra el agarre izquierdo en el lado izquierdo del pecho y sube la mano a la boca sin parar: la comida sale en la mano, el mando vibra y al llegar a la boca recuperas vida. Si la sueltas antes, vuelve a la bolsa.
- **Radar en la muñeca** (menú VR > **Settings** > **HUD and screens** > **Radar** > **Radar on wrist**): mira el dorso de tu muñeca izquierda, como un reloj, y verás el radar y la munición.
- **Radar en el salpicadero** (menú VR > **Settings** > **HUD and screens** > **Radar** > **Radar on the dash**, apagado de fábrica): en un vehículo el radar sale del panel y se queda en el salpicadero como un GPS, fijo en la cabina. Esa fila lo enciende; las de debajo lo mueven (**To the right**, **Height**, **Ahead**) y le cambian el tamaño (**Size**). *De momento solo está compilado: aún no se ha probado con unas gafas.*

### Tu cuerpo en la habitación

<img src="guide/es/body.svg" alt="Tu cuerpo en la habitación" width="900">

- Agáchate e inclínate de verdad: el personaje se agacha y se inclina contigo.
- **Sentado:** menú VR > **Settings** > **Body** > **Play seated**, cuando ya estés sentado recto. El personaje sigue de pie.
- Da pasos de verdad: el personaje camina contigo hasta quedar otra vez bajo tu cabeza.
- **Cuánto cuerpo ves:** menú VR > **Settings** > **Body** > **Body shown**: nada, solo las manos, solo los brazos, torso y brazos, o todo el cuerpo. La ropa no se recorta con ello.
- **¿Las manos no caen justo en los mandos?** Menú VR > **Settings** > **Body** > **Hands at real size** (apagado de fábrica) las mueve los 2 a 4 cm que hay entre el esqueleto del personaje y cómo lo dibuja el juego. *De momento solo está compilado: aún no se ha probado con unas gafas.*

### Teclado (con Bloq Num)

<img src="guide/es/keyboard.svg" alt="Teclas del teclado" width="900">

| Tecla | Qué hace |
|---|---|
| Num 0 | Activar o apagar la VR |
| Num 5 | Recentrar (hacia donde miras pasa a ser «el frente») |
| Ctrl + Alt + M | Menú VR |
| Ctrl + Num 0 | Punto de mira sí / no |
| Ctrl + Alt + Num 1 | HUD para las gafas sí / no (mod del HUD) |
| Ctrl + Alt + Num 2 / Num 3 | HUD más pequeño / más grande |
| Ctrl + Alt + Num 8 / Num 5 | HUD arriba / abajo |
| Ctrl + Alt + Num 0 | Retícula central sí / no |
| Ctrl + Alt + Num 4 / Num 6 | HUD a la izquierda / a la derecha |

Las demás combinaciones de Ctrl o Mayús con el teclado numérico son pruebas de desarrollo: mejor no tocarlas mientras juegas.

## El menú VR

Se abre con **los dos sticks apretados medio segundo** o con **Ctrl + Alt + M**. Con un mando de Xbox es igual: sus dos sticks apretados, y después el stick izquierdo o la cruceta, A y B (un toque corto de los dos sticks sigue siendo el tiempo bala del juego, al soltarlos). Te mueves con el stick izquierdo o con la cruceta: arriba y abajo eligen una fila, izquierda y derecha cambian su valor. **A** elige y **B** vuelve atrás (en la primera página, B cierra el menú). En una fila que abre una página, derecha la abre e izquierda vuelve a la página anterior. Con el teclado: flechas, Intro y Retroceso. Con el menú abierto no andas. Los cambios se aplican al momento y se guardan solos. El menú está en inglés.

La primera página tiene lo que más se usa; cada página se abre en la fila con su nombre.

| Página | Qué se ajusta |
|---|---|
| Primera página | **VR on** (como Num 0), **Recenter** (hacia donde miras pasa a ser «el frente», como Num 5), **Controls** (Motion o Gamepad), las páginas Picture, On foot, Vehicles y Settings, y **Exit game** (salir del juego) |
| Picture | Profundidad 3D y su fuerza, más relieve a lo lejos (**More depth far away**), el centro nítido (**Sharp middle**) y dónde va la parte nítida (**Sharp part follows**) |
| Picture > Size of the view | El ancho, el alto y la parte de arriba de la vista; **Steam Frame defaults** pone las tres como mejor se vieron en un Steam Frame |
| On foot | A pie: cámara (**Camera on foot**: primera o tercera persona), giro (suave, o a saltos de 15° a 90°), mirar atrás, el cuerpo sigue a la vista y mirar alrededor al correr |
| On foot > Third person view | Distancia, altura y lado |
| Vehicles | Cámara (**Camera in vehicles**: primera o tercera persona), altura del asiento, asiento adelante y viaje estable (**Steady ride**) |
| Vehicles > Outside views | Distancia y altura de la tercera persona, vista al subir y bajar (**Getting in view**) y la escena de los choques (**Crash cinematic**) |
| Vehicles > Body and steering | Ocultar el torso al subir y si se inclina, volante con la mano, las dos manos en el volante, inclinarse en la moto y giro con el paracaídas |
| Settings | La lista de las páginas siguientes: lo que se ajusta una vez |
| Settings > HUD and screens | Escenas en 3D, distancia y ancho de la pantalla plana y tamaño del menú |
| ... > HUD panel | Distancia, tamaño, altura, seguir la mirada y brillo |
| ... > Radar | Radar en la muñeca; radar en el salpicadero y su sitio: a la derecha, altura, adelante y tamaño |
| Settings > Body | **Calibrate** (altura y brazos), altura, largo de brazos, jugar sentado, cuánto cuerpo se ve (**Body shown**) y las manos a su tamaño real (**Hands at real size**) |
| Settings > Weapons | Dos manos, culata virtual y retroceso |
| ... > Weapon in hand | El arma que llevas: dónde queda en tu mano y cómo está girada; **Back to normal** |
| ... > Reloading | Recargar solo a mano, corredera, palanca, bomba, cartuchos de uno en uno y abrir los cañones |
| ... > Aiming | Punto de mira, su opacidad y tamaño, ocultar la cruz de apuntar, mira telescópica y su aumento |
| Settings > Hands | Coger cosas, lanzar con el brazo, cuchillos y bates, puertas con la mano, escalar con las manos y comida del pecho |
| Settings > Controllers | Vibración, vibración según el arma, zona muerta y anillos de ayuda (**Guide lights**) |
| Settings > Advanced | Cómo se enseña el juego (automático, pantalla, VR), el HUD en su panel, tamaño de imagen, ancho extra al girar, fondo lejano plano y rueda de armas en 3D |

Algunas de estas filas:

- **Picture > Sharp middle** da todo el detalle a una parte de la imagen y menos a los bordes, con menos trabajo para la tarjeta gráfica. **Sharp part follows** dice dónde va esa parte: en el centro de la imagen, de frente o donde miras (para esto hace falta compartir el seguimiento de los ojos en SteamVR, en los ajustes de Steam Link).
- **Picture > Size of the view > Width of the view** y **Height of the view** son cuánto dibuja el juego: 1.00 es lo que ven tus ojos. Más bajo es más nítido, y por debajo de 1.00 sale negro a los lados, o arriba y abajo. **Top of the view** recorta solo por arriba: prueba 0.80.
- **Vehicles > Seat height:** bájalo si miras por la parte de arriba del parabrisas, y después recentra.
- **Exit game** cierra el juego desde las gafas. Pregunta dos veces: pulsa A y, un momento después, otra vez A. El juego se cierra tal como está, así que guarda antes.
- **Settings > Advanced** es solo para cuando algo se ve o funciona mal, y es mejor no tocarlo. **Picture size** es para cuando el mundo se mueve contigo o contra ti al girar la cabeza. **Extra width in turns** dibuja más ancho mientras giras rápido la cabeza, y solo en los giros que lo necesitan (`square_turn_need = false` en `vivr_host.toml`: en todos): más es menos negro en el borde.

Los ajustes que nadie cambia mientras juega no tienen fila y siguen en los archivos: en `vivr_host.toml`, `fps_lock`, `delay_frames` y `predict_ms`; en `vivr.toml`, `sharp` (sin efectos de cámara), `no_spread`, `hide_clothes` (todavía no funciona, mira [Status](../README.md#status)), `body_lean`, `turn_body`, `turn_angle`, `strafe`, `head_hide`, `head_position`, `camera_lead`, `mag_drops`, `mag_show`, `reload_sounds`, `gun_fingers` y `gun_on_back`. Casi todos están también en el lanzador. Si habías cambiado en el menú uno de los de la segunda lista, está en `settings.toml`, que es el que manda: cámbialo ahí. La tercera persona y las escenas en 3D necesitan `head_position` y `camera_lead` encendidos, como vienen.

El radar en el salpicadero y **Flat far scenery** de momento solo están compilados: aún no se han probado con unas gafas.

## Archivos de ajustes

Los archivos de ajustes están en la carpeta de mods del emulador, junto a los DLL. El menú y el lanzador los escriben por ti; tócalos a mano solo para lo que ellos no tienen (cada línea está explicada en el archivo):

- `vivr_host.toml`: imagen en las gafas, profundidad 3D, panel del HUD y mandos. Lo que guardes se aplica al momento, también con el juego abierto.
- `vivr.toml`: el mod (cámara, cuerpo, brazos, armas y teclas).
- `vivr_hud.toml`: el mod del HUD.
- `settings.toml` en `<juego>\mods\vivr\`: lo que el menú VR guarda para el mod. Manda sobre `vivr.toml`.

## Disposición de los Touch de Quest

Esta es la disposición del mod original. Se usa con los mandos Touch de Quest, con otros mandos que un runtime de OpenXR le dé al mod como si fueran Touch, y con los mandos de Steam Frame cuando pones `frame_controller = false` en `vivr_host.toml`. Estos mandos tienen menos botones que un mando de Xbox, así que los agarres y el stick derecho hacen de los que faltan. Este proyecto solo se ha jugado con unas Steam Frame; este apartado se conserva de la guía del original.

Todo lo que en esta guía se hace con un agarre como mano (fundas, cargadores, puertas, escaleras, coger cosas, el volante) es igual en esta disposición. Lo que cambia está aquí abajo.

### Touch de Quest: a pie

<img src="guide/es/controllers.svg" alt="Qué hace a pie cada botón de los dos mandos de Quest" width="900">

*Mandos de Quest.*

<img src="guide/es/combos.svg" alt="Combinaciones de botones en los mandos de Quest: menú VR, cruceta, teléfono, mapa, rueda de armas, cubrirse, agarrar a alguien y pestañas" width="900">

*Mandos de Quest.*

| Mando | En el juego |
|---|---|
| Stick izquierdo | Andar (hacia donde miras; de lado y hacia atrás andas sin girarte) |
| Stick derecho | Girar (suave, o a saltos si lo pones en el menú). Hacia atrás: media vuelta (menú VR > **On foot** > **Look back**) |
| Gatillo derecho | Disparar (RT) |
| Gatillo izquierdo | Apuntar (LT) |
| A, X, Y | A, X, Y del mando (X e Y están en el mando izquierdo) |
| B | Tiempo bala (el L3+R3 del juego); se apaga con `b_bullet_time = false` en `vivr_host.toml`. Ningún botón te agacha: agáchate de verdad |
| Apretar el stick izquierdo | L3 |
| Apretar y soltar el stick derecho | R3 |
| Botón de menú (mano izquierda) | Start (menú de pausa) |
| Stick derecho apretado e inclinado | Cruceta (arriba: teléfono). Con el izquierdo sigues andando |
| Stick derecho apretado + botón de menú | Vista / Atrás (mapa) |
| Stick derecho apretado e inclinado hacia abajo | Un toque: el radar y las barras. Mantenido: los marcadores del juego en el mundo, cada uno encima de su sitio. Mira uno para ver sus datos; el gatillo derecho lo fija como destino y el botón de menú lo enseña en el mapa |
| Agarre izquierdo mantenido, a pie | Rueda de armas (LB), salvo en el cinturón (cargador) y cuando saca comida del pecho |
| Stick derecho apretado + agarre derecho | Cubrirse y salir de la cobertura (RB) |
| Gatillo izquierdo + agarre derecho, sin armas | Agarrar a la persona que tienes delante; suelta los dos para dejarla ir |
| Agarres, en el menú de pausa | Pestaña anterior / siguiente |
| **Los dos sticks apretados medio segundo** | **Menú VR** |
| Agarres | Sacar y guardar las armas del cuerpo (fundas), coger cosas, subir escaleras |

- **Rueda de armas:** mantén cerrado el agarre izquierdo y señala lo que quieras con el stick derecho; el agarre derecho cambia entre armas y artículos. Al abrir la mano izquierda te lo quedas. En el cinturón el agarre coge un cargador, y en el lado izquierdo del pecho saca comida si subes la mano nada más cerrarlo; si dejas la mano quieta ahí, el agarre abre la rueda de armas.
- **Teléfono:** aprieta el stick derecho e inclínalo hacia arriba para sacarlo (el arriba de la cruceta). Después te mueves con el stick derecho, **A** elige y **B** vuelve atrás.
- **Comer, beber y bucear** son el RB del juego: el agarre derecho, solo cuando el juego lo permite.

### Touch de Quest: en coche

<img src="guide/es/car.svg" alt="Qué hacen los mandos de Quest en coche" width="900">

*Mandos de Quest.*

- El stick izquierdo conduce (adelante acelera, atrás frena o da marcha atrás) y el gatillo derecho es el freno de mano.
- **Aprieta el agarre izquierdo** para sacar la pistola. Se queda en la mano izquierda al soltarlo: apunta con ella y dispara con el **gatillo izquierdo**. Mientras mantienes el agarre, el stick derecho también conduce. Con esa mano en el volante, su gatillo no dispara.
- **Volante con las manos:** como en [En coche y en moto](#en-coche-y-en-moto). Con una mano en el volante el stick es para acelerar y frenar; solo gira si lo empujas bien hacia un lado. Al soltarlo con las dos vuelves a girar con el stick izquierdo.
- **Mirar atrás:** mantén el stick derecho hacia atrás. Con el agarre izquierdo cerrado en la pistola no, porque entonces ese stick conduce.
- Los demás botones son los de la tabla de [En coche y en moto](#en-coche-y-en-moto), con A como freno de mano igual que el gatillo derecho, y con el stick derecho apretado e inclinado como cruceta.

### Touch de Quest: en el aire

<img src="guide/es/aircraft.svg" alt="Qué hacen los mandos de Quest en avión o helicóptero" width="900">

*Mandos de Quest.*

- **Aviones y helicópteros:** el gatillo derecho da potencia y el izquierdo la quita. El stick izquierdo pilota, X y B giran. Aprieta el stick izquierdo para el tren de aterrizaje y mantén el derecho hacia atrás para mirar atrás.
- **Disparar:** solo se puede desde aeronaves armadas, y empiezan sin arma elegida. Aprieta el stick derecho, cierra el agarre izquierdo, señala un arma con el stick derecho y abre la mano. Se dispara con el agarre derecho.

<img src="guide/es/parachute.svg" alt="Qué hacen los mandos de Quest con el paracaídas" width="900">

*Mandos de Quest.*

- **Paracaídas:** A lo abre mientras caes. Cada gatillo es el freno de su lado. Para disparar, mantén el gatillo izquierdo y aprieta el agarre derecho: una bala cada vez.

## Fallos conocidos

De la guía del mod original, vistos en el montaje de sus autores y sin volver a comprobar con unas Steam Frame:

- Las granadas cegadoras están sin probar.
- Al mirar recto hacia abajo agachado, aún se puede cortar una esquina de la manga.
- A veces el juego se cierra unos 5 segundos después de arrancar. También pasa sin ningún mod: ábrelo otra vez.

Los de este proyecto están en el README, en [Status](../README.md#status) y en [Troubleshooting](../README.md#troubleshooting). Entre ellos: si se dibuja menos que el cuerpo entero, la ropa se queda y puede estorbar.

## Si algo va mal

| Problema | Prueba esto |
|---|---|
| No se ve nada en las gafas | Ponte las gafas y conéctalas con Steam Link antes de abrir el juego. Comprueba que SteamVR es el runtime de OpenXR activo (ajustes de SteamVR) y que `vivr_host.dll` está en la carpeta de mods del emulador. |
| Los mandos no hacen nada | Ten las gafas puestas y cierra el menú de Steam: con él abierto el juego se ve pero no recibe los mandos. En VODKA, puede que el emulador lea los mandos con `SDL3.dll`: ábrelo con el lanzador o con `play_vr_vodka.cmd`, o define la variable de entorno `LARP_SDL=0` (VODKA 0.7.7 o posterior), o saca `SDL3.dll` de la carpeta de VODKA. |
| La imagen tiembla o se ve doble | Apaga la generación de fotogramas en el emulador (F10). |
| Todo parece demasiado grande o con zoom | Menú VR > **Picture** > **3D depth** (necesita DLSS como escalador del emulador). Si el mundo se mueve contigo o contra ti al girar la cabeza: **Settings** > **Advanced** > **Picture size**. |
| La imagen se ve blanda, o los extremos quedan negros | Menú VR > **Picture** > **Size of the view** > **Width of the view**: bájalo para una imagen más nítida; por debajo de 1.00 los extremos quedan negros. |
| En un vehículo miras por la parte de arriba del parabrisas | Menú VR > **Vehicles** > **Seat height**: bájalo y después recentra. |
| Las manos o el cuerpo no te cuadran | Menú VR > **Settings** > **Body** > **Calibrate**, y luego ajusta allí **Arm length** con una cinta métrica. |
| La vista mira hacia otro lado | Menú VR > **Recenter**, o Num 5. |
| Te mareas | Menú VR > **On foot** > **Turn**: giro a saltos. Menú VR > **Vehicles** > **Steady ride**: **High**. Ten los fotogramas por segundo del juego tan altos como puedas. |
| El juego se ha cerrado | Guarda `vivr_host.log` y `vivr.log` (mira abajo). |

Hay más, visto en el montaje de este proyecto, en el apartado [Troubleshooting](../README.md#troubleshooting) del README.

**Avisos de fallos:** guarda los dos registros, `vivr_host.log` (en la carpeta de mods) y `vivr.log` (en la carpeta de mods o en `<juego>\mods\`), quita tu nombre de usuario de las rutas que tengan y cuenta el fallo en el repositorio de este proyecto. No mandes los fallos de este proyecto a los avisos del mod original: sus autores no mantienen esta versión.
