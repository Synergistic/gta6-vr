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
- **Ropa:** si se dibuja el cuerpo (menú VR > **Hands, weapons** > **Body shown**), de momento se ve mejor una camiseta de manga corta (una manga larga puede estirarse un momento).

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
2. Cuando ya estés en la partida, mantén medio segundo **el botón Menú o los dos sticks apretados** para abrir el menú VR y elige **VR on**. Con el teclado: **Num 0**. Desde ese momento la vista es tu cabeza. En una escena, o mientras el juego enseña algo con una cámara suya, basta con pulsarlo una vez: la VR entra sola un momento después de que acabe (mientras tanto la fila dice «waiting», hasta 3 minutos). Si lo pulsas otra vez, se cancela. Si la imagen se queda atascada en una de esas cámaras, una pulsación más justo después de cancelar fuerza la VR.
3. Ponte como vayas a jugar, de pie o sentado, mira al frente y elige **Recenter** en el menú (con el teclado: **Num 5**).
4. La primera vez, calibra tu cuerpo: menú VR > **Settings** > **Calibrate**. Ponte recto con los brazos en cruz (una T), pulsa **A** y quédate quieto hasta que el mensaje diga que está calibrado. Así se miden tu altura y el largo de tus brazos, para que el cuerpo y las manos te cuadren. Si los brazos siguen cortos o largos, mide desde la punta del hombro hasta la muñeca y ponlo en **Arm length**, en la misma página (se aplica al momento).

<img src="guide/es/calibrate.svg" alt="Calibrar: de pie con los brazos en cruz, pulsa A y quédate quieto 4 segundos" width="900">

En las escenas estás dentro, en 3D: las ves desde donde se graban, miras alrededor con la cabeza y cada plano nuevo empieza delante de ti. Si las prefieres en la pantalla plana, apaga «Escenas en 3D» en el lanzador. En las llamadas, en las tiendas y con otras cámaras del guion se vuelve solo a la pantalla plana, y después regresa la VR.

## Los mandos

### Mandos de Steam Frame

<img src="guide/frame-controllers.svg" alt="Los mandos de Steam Frame: cada botón es el del mando de Xbox con su mismo nombre, y los agarres son tus manos" width="760">

*El dibujo está en inglés.*

El mod pide a SteamVR la disposición propia de los mandos de Steam Frame (`XR_VALVE_frame_controller_interaction`) y se los da al juego como un mando de Xbox. Cada control es el del mando con su mismo nombre, y el mod no cambia ninguno. Los agarres nunca son un botón: son tus manos.

| Mando de Steam Frame | En el juego |
|----------------------|-------------|
| Stick izquierdo | Andar (hacia donde miras; de lado y hacia atrás andas sin girarte). Con `move_dir = "hand"` en `vivr_host.toml`: hacia donde apunta la mano izquierda |
| Apretar el stick izquierdo | L3 |
| Stick derecho | Girar (suave, a la velocidad de menú VR > **On foot** > **Turn speed**, o a saltos si lo pones ahí). Hacia atrás: media vuelta («Mirar atrás» en el lanzador) |
| Apretar el stick derecho | R3, mientras lo tengas apretado |
| Gatillo izquierdo | Apuntar (LT) |
| Gatillo derecho | Disparar (RT) |
| Botón superior izquierdo | LB. Mantenido: la rueda de armas |
| Botón superior derecho | RB: cubrirse y salir de la cobertura; comer, beber y bucear cuando el juego lo permite |
| A, B, X, Y (todos en la mano derecha) | A, B, X, Y del mando |
| Cruceta (mano izquierda) | Cruceta. Arriba: teléfono. Abajo, un toque: el radar y las barras; mantenida: los marcadores del juego en el mundo. También mueve el menú VR |
| Botón Vista (mano izquierda) | Vista / Atrás (mapa) |
| Botón Menú (mano derecha) | Start (menú de pausa), al soltarlo. **Mantenido medio segundo: el menú VR** |
| Botones superiores, en el menú de pausa | Pestaña anterior / siguiente |
| **Los dos sticks apretados medio segundo** | **Menú VR** |
| Agarres | Tus manos |

Tus manos son las del personaje: los brazos y los dedos siguen a los mandos, y el arma dispara hacia donde apunta en tu mano. Con un agarre sacas y guardas las armas en las fundas, coges un cargador del cinturón, coges cosas y las lanzas, mueves puertas, subes escaleras y sujetas el volante. Los apartados de abajo cuentan cómo.

**La rueda de armas:** mantén el botón superior izquierdo y señala lo que quieras con el stick derecho; el botón superior derecho cambia entre armas y artículos. Suelta el botón superior izquierdo para quedártelo. La rueda se abre sobre la vista en 3D, en el panel del juego; si prefieres verla en pantalla plana, apaga «Rueda de armas en 3D» en el lanzador.

**Los marcadores:** con la cruceta mantenida hacia abajo, cada marcador del juego sale encima de su sitio. Mira uno para ver sus datos. Fijarlo como destino es el R3 del juego (aprieta el stick derecho), y Vista lo enseña en el mapa. Con `markers_in_world = false` en `vivr_host.toml` los marcadores vuelven al panel.

**B y el tiempo bala:** aquí B es la B del propio juego, que agacha al personaje; también puedes agacharte tú de verdad. El tiempo bala es el L3+R3 del propio juego: los dos sticks apretados un momento; empieza al soltarlos. Si los mantienes medio segundo, se abre el menú VR en su lugar. Para que los dos sticks sean solo el tiempo bala, y al momento: en el lanzador, «Abrir el menú VR» > «Solo el botón Menú» (`menu_open = "button"` en `vivr_host.toml`).

`vivr_host.log` dice `headset: the Steam Frame controllers' own layout is in use` y `pad: the Steam Frame layout: ...` cuando esta disposición está en uso. Con `frame_controller = false` en `vivr_host.toml` no se pide a SteamVR: los mandos de las Frame llegan entonces al mod como si fueran los Touch de Quest, con la [disposición de los Touch de Quest](#disposición-de-los-touch-de-quest).

### Jugar con un mando

En menú VR > **Settings** > **Controls** eliges cómo juegas:

- **Motion** (de fábrica): con las manos, como cuenta el resto de esta guía.
- **Gamepad:** con los botones del propio juego, en los mandos de Steam Frame usados como un mando normal o en uno de verdad. Todos los gestos de las manos quedan apagados (fundas, recarga, lanzar, puertas, volante...) y se apunta con el stick derecho; un punto enseña dónde. La vista sigue a tu cabeza. Tus ajustes de gestos se conservan para cuando vuelvas a **Motion**.

A pie, con **Gamepad** se anda, se corre y se gira igual que con **Motion**: el stick va hacia donde miras. Una opción lo cambia («Mirar alrededor al correr» en el lanzador, apagada de fábrica):

- **Corriendo:** mientras mantienes el stick izquierdo puedes mirar alrededor y seguir corriendo en la misma dirección. El stick derecho curva el camino.
- **Parado:** el cuerpo gira rápido hacia donde miras, y al volver a empujar el stick vas hacia allí.

*El giro rápido y la mirada libre de momento solo están compilados: aún no se han probado con unas gafas.*

**Body follows view** (menú VR > **On foot**; de fábrica, encendida con **Gamepad**, donde se probó con unas gafas y gustó más, y apagada con **Motion**; **On** u **Off** la fijan para los dos) mantiene el cuerpo hacia donde miras al andar sin arma, igual que con un arma en la mano, y así vas hacia allí desde el primer momento; al esprintar manda el juego.

**Un mando emparejado con las gafas:** Steam Link no lo pasa al PC durante la VR. Un pequeño programa en las Steam Frame lo envía por la red de tu casa y trae de vuelta la vibración del juego. [Su página](../tools/headset_pad/README.md) (en inglés) cuenta cómo prepararlo. En el PC, en `vivr_host.toml`: `net_pad = true`, y en `net_pad_key` la clave que enseñan las gafas. Esa clave es secreta: quítala antes de dar el archivo a nadie. `net_pad_rumble` es la fuerza de la vibración (de 0 a 1). *Probado con un 8BitDo SN30 Pro+: funcionan todos los botones, sticks y gatillos, y también la vibración del juego.*

### Armas

<img src="guide/es/holsters.svg" alt="Dónde están las armas: largas en los hombros, pistolas en las caderas, el resto en el pecho" width="900">

- **Sacar un arma:** lleva la mano a donde se lleva el arma y aprieta el agarre: las pistolas en las caderas (la primera a la derecha, la segunda a la izquierda), las armas largas en los hombros y el resto (cuerpo a cuerpo, arrojadizas) en el pecho. El mando vibra cuando la mano está en una funda. La cadera derecha es solo para la mano derecha. Con `holster = false` en `vivr.toml` se apagan las fundas: entonces sacas las armas con la rueda de armas.
- **Guardarla:** llévala a su sitio, o a uno vacío, y aprieta el agarre.

<img src="guide/es/two-hands.svg" alt="Sujetar un arma con las dos manos" width="900">

- **Dos manos:** acerca la mano izquierda al arma (bajo el cañón en un fusil, junto a la mano derecha en una pistola). Se agarra sola y se suelta al apartarla (menú VR > **Hands, weapons** > **Two-handed weapons**).

<img src="guide/two-hands-photo.jpg" alt="Una pistola sujeta con las dos manos en el juego" width="640">

<img src="guide/es/reload.svg" alt="Recargar a mano" width="900">

- **Recargar a mano:** baja la mano izquierda al cinturón y cierra el agarre para coger un cargador. Mantenlo cerrado y llévalo al arma. Si abres la mano por el camino, lo sueltas. Un anillo te enseña dónde ir: ámbar es «ve ahí» y verde es «ya estás» («Luces de ayuda» en el lanzador). Una sola fila dice cómo se recarga, menú VR > **Gestures** > **Reload by hand**: **Both** (como viene: el juego también recarga por ti), **Only by hand** (a pie todo queda en tus manos) u **Off** (solo recarga el juego). En un vehículo recarga el juego, como siempre.
- **Cada arma a su manera** (la misma fila; en el lanzador está cada cosa por separado, y la fila dice entonces «mixed» hasta que la cambies; el cargador que cae es `mag_drops` en `vivr.toml`):
  - El cargador vacío cae solo. Para soltar uno a medias, pulsa **X** y coge otro del cinturón.
  - **Pistola** cargada desde vacía: tira de la corredera hacia atrás con la mano izquierda.
  - **Fusil o subfusil** cargado desde vacío: tira de su palanca hacia atrás con la mano izquierda.
  - **Escopeta de bombeo:** después de cada tiro, lleva la bomba atrás y adelante con la mano izquierda.
  - **Escopetas y revólveres:** los cartuchos entran de uno en uno.
  - **Escopeta de dos cañones:** con la mano izquierda en los cañones, cierra el agarre y tira rápido hacia abajo para abrirla. Mete los cartuchos con ella abierta y sube los cañones desde abajo para cerrarla. Abierta no dispara. **X** también la abre y la cierra.
- **Gatillo ligero:** a pie, con un arma cargada en la mano, basta un quinto del recorrido del gatillo para disparar (`first_shot_fast = false` en `vivr.toml`: hacia la mitad, como en el juego). No en el modo Gamepad. *De momento solo compilado.*
- **Fill up ammo** (menú VR > **Settings**): toda la munición que puedas llevar, para cada arma que tengas. *De momento solo compilado.*
- **Culata virtual:** un arma larga sujeta con las dos manos tiembla menos, como con la culata en el hombro. En menú VR > **Hands, weapons** > **Virtual stock** eliges cuánto (de fábrica, **Medium**) o la apagas.
- **Balas rectas:** las balas van justo a donde apunta el arma, sin dispersión. Se cambia con `no_spread` en `vivr.toml` o en el lanzador: 1 deja abrirse los perdigones de las escopetas y 0 deja todo como en el juego.
- **Mira telescópica:** con un rifle de francotirador, llévalo al ojo y mira a lo largo de él. Verás por la mira, y la bala va a donde está la cruz. Baja el rifle para salir. El aumento va de 2 a 10 con «Aumentos de la mira» en el lanzador, y se apaga en «Mira telescópica».
- **Puños:** a pie y sin armas, mantén un gatillo para cerrar esa mano y muévela rápido para dar un puñetazo (se apaga con `fists = false` en `vivr.toml`). El gatillo izquierdo solo sigue sirviendo para hablar, saquear y fijar un blanco.
- **Cuchillos y bates:** mantén el gatillo derecho y da el golpe moviendo rápido el brazo. Se apaga en menú VR > **Gestures** > **Knives and bats**, y entonces ataca el gatillo.
- **Si un arma queda mal en tu mano:** cógela, abre el menú y entra en **Hands, weapons** > **Weapon in hand**. Puedes moverla (adelante, arriba, a la derecha), girarla (la boca hacia arriba o hacia un lado) e inclinarla, y ves cómo cambia. Cada arma guarda lo suyo, también al cerrar el juego. **Back to normal** la deja como estaba.
- **Punto de mira:** un punto donde dará la bala, encendido de fábrica. Ctrl + Num 0 lo oculta o lo enseña (también en menú VR > **Hands, weapons** > **Aim dot**). A pie está sobre lo que alcanza el disparo, a su misma distancia.

### Lanzar y coger cosas

<img src="guide/es/throw.svg" alt="Lanzar con el brazo" width="900">

- **Granadas y botellas:** mantén el gatillo, mueve el brazo y suéltalo: salen hacia donde las lanzas. Si sueltas el gatillo con la mano quieta, el juego lanza como siempre (menú VR > **Gestures** > **Throw by hand**).

<img src="guide/es/pick-up.svg" alt="Coger cosas" width="900">

- **Cosas sueltas:** acerca una mano vacía a algo pequeño. Si el mando vibra, cierra el agarre para cogerlo; da impulso y suelta para lanzarlo (menú VR > **Gestures** > **Pick things up**).

### Puertas

- **Con la mano:** pon la mano vacía en la puerta, cierra el agarre cuando vibre el mando y tira o empuja: la puerta sigue a tu mano. También puedes empujarla con la mano abierta (menú VR > **Gestures** > **Doors by hand**).
- Las cerradas con llave no se abren. Andar contra una puerta la sigue abriendo, como siempre.

### En coche y en moto

<img src="guide/car-photo.jpg" alt="La vista desde el asiento del conductor" width="640">

- La vista es la cabina del coche; inclínate para mirar por la ventanilla.
- **Dónde te sientas:** si miras por la parte de arriba del parabrisas, baja menú VR > **Driving** > **Seat height** y recentra. **Seat forward** lleva tus ojos adelante o atrás.
- **La misma altura en todos los coches:** en cuanto te sientas al volante y miras adelante, el mod ve dónde está el volante y tus ojos van con suavidad a la misma altura sobre él, sea cual sea el coche. **Seat height** se suma a esa altura, así que basta con ajustarla una vez; si ya la habías ajustado, empieza otra vez desde 0. Necesita la profundidad 3D. Para quitarlo: «Altura según el volante» en el lanzador (`veh_eye_wheel` en `vivr.toml`). La distancia al volante se pone de la misma manera (`veh_eye_reach`). *La distancia de momento solo está compilada: aún no se ha probado con unas gafas.*
- **El asiento de cada coche se recuerda** para la próxima vez que juegues (`mods\vivr\seats.txt`), una vez medido conduciendo un rato con calma. Si uno quedó mal: menú VR > **Driving** > **Forget seats**. *De momento solo compilado.*
- **Al subir:** la vista va al asiento con un solo movimiento tranquilo y espera allí, sin seguir la cabeza del personaje (`veh_calm_entry = false` en `vivr.toml`: como antes).
- **Subir visto desde atrás:** en el lanzador, «Vista al subir y bajar» en tercera persona muestra al personaje subir (y hacer el puente) desde atrás, ya desde la puerta, y te sienta cuando el personaje se queda quieto; al bajar, igual. Con esa opción en primera persona, «Personaje invisible al bajar», a su lado: al bajar de un coche no se dibuja tu personaje y la vista gira con calma hacia la puerta («Giro hacia la puerta»: cuánto tarda).
- **Carreteras con baches:** las sacudidas rápidas del vehículo no llegan a tu vista; menú VR > **Driving** > **Steady ride** dice cuánto (Off, Low, Medium, High, Lock; viene en High). Con Lock la vista queda nivelada también en las cuestas.
- **Golpes y vuelcos:** llegan a tu vista despacio y pequeños, y la vista sigue nivelada si el vehículo vuelca (`veh_calm_view`). Al salir de uno volcado, o despedido en marcha, la imagen queda en negro hasta que tu personaje está de pie (`veh_out_dark`). Las dos cosas son nuevas y aún no se han probado con las gafas; están en la página **Tests**.
- **Al subir no ves al personaje:** no se dibuja hasta que se sienta. Si apagas «Personaje invisible al subir» en el lanzador ves trabajar sus brazos, y solo falta su torso hasta que tu vista y su cabeza vuelven a coincidir (`veh_entry_hide` en `vivr.toml`).
- **Ante un coche cerrado,** mientras usas la ganzúa o copias la llave con el móvil, la vista va a un buen sitio y se queda quieta hasta que se abre la puerta (`veh_tool_view` en `vivr.toml`), y el panel enseña entera la imagen del juego (`ui_games` en `vivr_host.toml`), igual que al hacer el puente.
- **En una caja fuerte:** enciende menú VR > **Tests** > **View at a safe** (`safe_view` en `vivr.toml`, encendido de fábrica). La vista va delante de las manos de tu personaje y se queda quieta hasta que se levanta. *Solo compilado, sin probar.*
- **Copiar la llave a mano:** enciende menú VR > **Gestures** > **Key by hand** (`key_by_hand` en `vivr.toml`, apagado de fábrica). Cuando salga la imagen del juego, pon el móvil delante de la puerta: la puerta es el círculo del stick (un anillo verde pequeño enseña hacia dónde empujas), y donde ves el móvil sobre ella es el stick derecho. El stick sigue sirviendo. *Gustó con las gafas; el círculo en la puerta es posterior y está sin probar.*
- **Sin aliento tras correr mucho** la imagen sigue clara: se quitan el borde borroso y los colores apagados del juego (`no_breathless_blur` en `vivr.toml`; menú VR > **Tests** > **Clear when winded**). *Sin probar todavía.*
- **Ante un coche cerrado solo se dibujan tus manos,** con la ganzúa o el móvil (`veh_tool_hands_only` en `vivr.toml`, o el lanzador). No en el modo Gamepad. *De momento solo compilado.*
- **Tras un choque fuerte** la cámara lenta del juego se ve en la pantalla plana, y después vuelves a la primera persona. Para quedarte en primera persona, apaga «Escena de los choques» en el lanzador. Tu propio tiempo bala se queda en VR.
- **El mando conduce tal cual:** el gatillo derecho acelera, el izquierdo frena y el stick izquierdo gira. Para subir y bajar se usa el botón de siempre del juego.
- **Volante con las manos:** pon una mano donde está el volante y cierra su agarre. Gírala como si giraras el volante. Con una basta, y puedes ir cambiando de mano: mientras una lo sujete, el volante sigue girado. Gira el que más empuje de los dos, el stick izquierdo o el volante (menú VR > **Gestures** > **Steer by hand**). *Con los mandos de Steam Frame, de momento solo está compilado: aún no se ha probado con unas gafas.*
- **Los agarres sueltan tus manos:** las dos empiezan en el volante. Una pulsación corta de un agarre deja esa mano seguir a su mando, y otra la devuelve. La pistola se saca con el **botón superior izquierdo** (LB). En los mandos Quest Touch, que no lo tienen, es el agarre izquierdo con el stick derecho hundido.
- **El agarre izquierdo para la pistola:** apaga menú VR > **Gestures** > **Grip frees a hand**. Entonces coge el volante si esa mano está en el volante de un coche, y la pistola en cualquier otro sitio, por ejemplo junto a la ventanilla o levantada para apuntar. Si lo quieres solo para la pistola, apaga también «Volante con las dos manos» en el lanzador. En moto y en barco solo gira la mano derecha.
- **La pistola** se queda en la mano izquierda al soltar el agarre: apunta con ella. En un vehículo el juego dispara con RB, el botón superior derecho. La pistola se guarda cuando esa mano coge el volante, si sueltas el agarre con la mano en el regazo o tras unos 15 a 20 segundos sin usarla (`veh_gun_stays = false` en `vivr.toml`: nada más soltar).
- **Mirar atrás:** mantén el stick derecho hacia atrás y ves lo que tienes detrás; al soltarlo vuelves a mirar al frente («Mirar atrás» en el lanzador).
- **Los bordes de postes y gente parpadean** con la profundidad 3D: mira que `stereo_smooth` sea 3 en
  `vivr_host.toml`, como viene («Bordes tranquilos» en el lanzador).
- **La lluvia y la suciedad del cristal** pueden verse rotas con la profundidad 3D. En el lanzador, «Fondo lejano plano en vehículos» enseña lo que está más lejos de esos metros como un solo fondo plano (0 = apagado; prueba 6). *De momento solo está compilado: aún no se ha probado con unas gafas.*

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

La tercera persona te enseña el juego desde atrás, y sigues mirando alrededor con la cabeza. Menú VR > **On foot** > **Camera on foot** y menú VR > **Driving** > **Camera in vehicles** son dos ajustes aparte: puedes tener uno sin el otro.

- **A pie** ves al personaje entero. Mira alrededor con la cabeza. El stick derecho es como la cámara del juego, con el personaje en el centro: mantén el stick para ir alrededor del personaje, por encima o por debajo (hacia adelante la vista baja y mira hacia arriba, como en el juego; al revés con `third_updown = "over"` en `vivr.toml`; `third_turn_rate`, o el lanzador: con qué rapidez); la vista se inclina hacia él (`third_tilt` en `vivr.toml`: cuánto). Parado, se queda donde la pongas; al andar o correr vuelve despacio a su altura y a tu espalda (`third_come_most` en `vivr.toml`: con qué rapidez, 0 = nunca). **Recenter** también la devuelve a su sitio. En el lanzador, «Palanca derecha en tercera persona» por pasos: un toque a un lado pone la vista un octavo de vuelta más allá alrededor del personaje, y hacia atrás, a su espalda. **Off**: solo mira tu cabeza.
- **Al apuntar un arma,** el stick derecho es la puntería fina del juego mientras aprietas el gatillo izquierdo, y la vista gira con ella.
- **En un vehículo** la vista gira con él y se mantiene nivelada. Con el stick derecho hacia atrás lo ves desde delante.
- **La distancia y la altura** las pone la cámara del propio juego. Con `third_place = "own"` en `vivr.toml` las ponen las líneas `third_*` de ese archivo (también en el lanzador).
- Juegas con los botones: tus manos no hacen nada. En un vehículo, un agarre cerrado donde estaría el volante sigue girando; si te molesta, apaga **Steer by hand**.
- **Las paredes:** el juego mantiene su cámara fuera de las paredes, y la vista va con ella. Con `third_place = "own"` el mod busca las paredes él mismo (`third_walls`) y acerca la vista. *Esa búsqueda del mod de momento solo está compilada: aún no se ha probado con unas gafas.*

### En el aire

- **Aviones y helicópteros:** el gatillo derecho da potencia y el izquierdo la quita. El stick izquierdo pilota, X y B giran. Aprieta el stick izquierdo para el tren de aterrizaje y mantén el derecho hacia atrás para mirar atrás.
- **Disparar:** solo se puede desde aeronaves armadas, y empiezan sin arma elegida. Mantén el botón superior izquierdo, señala un arma con el stick derecho y suéltalo. Se dispara con el botón superior derecho.
- **Paracaídas:** A lo abre mientras caes. Cada gatillo es el freno de su lado, y la vista gira contigo («Girar con el paracaídas» en el lanzador). Para disparar, mantén el gatillo izquierdo y pulsa el botón superior derecho: una bala cada vez.

### Escaleras

<img src="guide/es/ladder.svg" alt="Subir una escalera" width="900">

- Camina de frente hacia la escalera para agarrarte. Después cierra un agarre y tira hacia abajo para subir, una mano tras otra, o usa el stick izquierdo (menú VR > **Gestures** > **Climb by hand**).

### Teléfono, comida y agua

- **Teléfono:** pulsa la cruceta hacia arriba para sacarlo. Después te mueves por él con la cruceta, **A** elige y **B** vuelve atrás.
- **WAiNK, apuntando:** con el escáner de coches abierto, a pie, apunta a un coche con la mano derecha como si llevaras una pistola. Un haz tenue enseña adónde: un anillo sobre un coche, ámbar al principio y verde cuando ya puedes escanearlo (mantén RB, el botón superior derecho), y un punto naranja sobre lo demás. Ese es el coche que escanea, mires donde mires (menú VR > **Gestures** > **Aim WAiNK by hand**, encendido de fábrica; con los controles en Gamepad no hace nada). Los coches a más de 16 m son cosa de `phone_aim_far`: el más lejano escaneado hasta ahora estaba a 30 m. Cuándo se pone verde es todavía una suposición (**Tests** > **WAiNK's green**). *El anillo ámbar aún no se ha probado con las gafas.*
- **Comer, beber y bucear** son el RB del juego: el botón superior derecho, cuando el juego lo permite.
- **Radar en la muñeca** (menú VR > **Settings** > **Radar and HUD** > **Radar on wrist**): mira el dorso de tu muñeca izquierda, como un reloj, y verás el radar y la munición.
- **Radar en el salpicadero** (menú VR > **Settings** > **Radar and HUD** > **Radar on the dash**, apagado de fábrica): en un vehículo el radar sale del panel y se queda en el salpicadero como un GPS, fijo en la cabina. Esa fila lo enciende; el lanzador lo mueve («Radar del salpicadero»: a la derecha, altura, hacia delante) y le cambia el ancho. *Se usa con las gafas, pero aún no se ha valorado.*

### Tu cuerpo en la habitación

<img src="guide/es/body.svg" alt="Tu cuerpo en la habitación" width="900">

- Agáchate e inclínate de verdad: el personaje se agacha y se inclina contigo.
- **Sentado:** menú VR > **Settings** > **Play seated**, cuando ya estés sentado recto. El personaje sigue de pie.
- Da pasos de verdad: el personaje camina contigo hasta quedar otra vez bajo tu cabeza.
- **Cuánto cuerpo ves:** menú VR > **Hands, weapons** > **Body shown**: nada, solo las manos, manos y antebrazos, solo los brazos, torso y brazos, o todo el cuerpo. Viene en solo las manos. Lo que no se enseña, ropa incluida, falta solo en tu propia vista: el personaje sigue vestido.
- **¿Las manos no caen justo en los mandos?** Menú VR > **Hands, weapons** > **Hands at real size** (encendido de fábrica) las mueve los 2 a 4 cm que hay entre el esqueleto del personaje y cómo lo dibuja el juego. *Se usa con las gafas, pero aún no se ha medido con una mano de verdad.*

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

Se abre con **el botón Menú mantenido medio segundo**, con **los dos sticks apretados medio segundo** o con **Ctrl + Alt + M**. Con un mando de Xbox es igual: su botón Menú (Start) o sus dos sticks, y después la cruceta, A y B. Un toque corto sigue siendo del juego, al soltar: el botón Menú pausa y los dos sticks son el tiempo bala. También funciona antes de entrar en VR; con el menú o el mapa del juego abierto, el botón es del juego y el menú VR no se abre. Con «Abrir el menú VR», en el lanzador (`menu_open` en `vivr_host.toml`), dejas solo uno de los dos, y el otro es del juego al momento. Un toque corto del botón Menú cierra el menú VR. Te mueves con la cruceta: arriba y abajo eligen una fila, izquierda y derecha cambian su valor. **A** elige y **B** vuelve atrás (en la primera página, B cierra el menú). En una fila que abre una página, derecha la abre e izquierda vuelve a la página anterior. Con el teclado: flechas, Intro y Retroceso. Los cambios se aplican al momento y se guardan solos. El menú está en inglés.

**Con el menú abierto sigues jugando:** los dos sticks, los gatillos, los botones superiores, los agarres, X e Y son del juego como siempre. Solo la cruceta (también la del móvil), A, B, Menú y View no lo son hasta que lo cierras. Los mandos sin cruceta (Quest) se mueven por el menú con el stick izquierdo, y el juego no recibe nada hasta que lo cierras. Con «Jugar con el menú VR abierto» apagado en el lanzador (`menu_walk = false` en `vivr.toml`), es así para todos, y el stick izquierdo también mueve el menú.

El menú es corto a propósito: lo que se cambia jugando. Lo demás está en el lanzador y en los archivos de ajustes. Cada página se abre en la fila con su nombre.

| Página | Qué se ajusta |
|---|---|
| Primera página | **VR on** (como Num 0), **Recenter** (hacia donde miras pasa a ser «el frente», como Num 5) y las páginas Picture, Driving, On foot, Gestures, Hands, weapons, Settings y Tests, y al final **Exit game** (salir del juego) |
| Picture | Profundidad 3D y su fuerza, movimiento más fluido (**Smoother motion**); el centro nítido (**Sharp middle**), alinearlo con tus ojos (**Line up sharp spot**) y deshacerlo; el ancho y el alto de la vista; **Steam Frame defaults** pone el centro nítido y la vista como mejor se vieron en un Steam Frame (el centro nítido sigue tus ojos desde el próximo inicio del juego) |
| Driving | Altura del asiento, asiento adelante, viaje estable (**Steady ride**), dirección suave (**Calm steering**), cámara (**Camera in vehicles**: primera o tercera persona) y olvidar los asientos (**Forget seats**) |
| On foot | A pie: cámara (**Camera on foot**: primera o tercera persona), giro (suave, o a saltos de 15° a 90°), velocidad del giro (**Turn speed**: 60, 100 o 150 grados por segundo, o la del juego) y el cuerpo sigue a la vista |
| Gestures | Lo que hacen tus propias manos: volante, soltar una mano con el agarre (**Grip frees a hand**), recargar, llave y cables a mano, coger cosas, lanzar con el brazo, cuchillos y bates, puertas, escalar y apuntar WAiNK. Con **Controls** en **Gamepad** está todo apagado |
| Hands, weapons | Dos manos, culata virtual, punto de mira, cuánto cuerpo se ve (**Body shown**) y las manos a su tamaño real (**Hands at real size**) |
| ... > Weapon in hand | El arma que llevas: dónde queda en tu mano y cómo está girada; **Back to normal** |
| Settings | **Controls** (Motion o Gamepad), **Calibrate** (altura y brazos), jugar sentado, tamaño del menú, hora del día, tiempo, toda la munición (**Fill up ammo**) |
| ... > Radar and HUD | Distancia, tamaño, altura y brillo del HUD; radar en la muñeca; radar en el salpicadero |
| Tests | Lo que se está probando ahora. Una pulsación de A pasa al valor siguiente (A es el normal); **All back to normal** pone todas en A, menos lo que eliges a tu gusto. **Record the camera** guarda lo que hace la cámara del juego durante 90 s, con la VR apagada mientras tanto, en un archivo junto a `vivr_host.toml`. «Next start»: se ve cuando el juego arranque de nuevo. Cada cambio queda en `vivr.log` con la hora |

Algunas de estas filas:

- **Picture > Smoother motion** rellena entre las imágenes del juego y los coches y las calles van más fluidos. **World** deja tus brazos y la cabina como los dibujó el juego. **Wait in cars** y **Wait always** (como viene) enseñan el mundo un poco más tarde, entre dos imágenes que dibujó el juego, y así hay menos que adivinar; tu cabeza nunca va tarde.
- **Picture > Sharp middle** da todo el detalle a una parte de la imagen y menos a los bordes, con menos trabajo para la tarjeta gráfica. «El centro sigue», en el lanzador, dice dónde va esa parte: en el centro de la imagen, de frente o donde miras (para esto hace falta compartir el seguimiento de los ojos en SteamVR, en los ajustes de Steam Link).
- **Picture > Line up sharp spot** es para cuando se ve nítido al lado de donde miras, como cuando las gafas se han movido en la cara: púlsalo, mira dos segundos el punto que sale de frente y un mensaje dice que está hecho. **Undo lining up** lo deja como antes. Solo se guarda cuánto se desviaba, como `dlss_center_eyes_offset` en `vivr_host.toml`.
- **Picture > Width of the view** y **Height of the view** son cuánto dibuja el juego: 1.00 es lo que ven tus ojos. Más bajo es más nítido, y por debajo de 1.00 sale negro a los lados, o arriba y abajo. «Parte de arriba de la vista», en el lanzador, recorta solo por arriba: prueba 0.80.
- **Driving > Seat height:** bájalo si miras por la parte de arriba del parabrisas, y después recentra.
- **Gestures > Grip frees a hand:** las dos manos empiezan en el volante; una pulsación corta de un agarre deja esa mano seguir a su mando y otra la devuelve. Las armas salen entonces con el botón superior izquierdo.
- **Gestures > Reload by hand** es una fila para siete ajustes (`reload_hand`, `reload_only_hand`, `rack_slide`, `pull_bolt`, `pump_shots`, `loose_rounds` y `break_open`). Si los pones uno a uno en el lanzador, la fila dice «mixed» y no los toca hasta que la pulsas: la primera pulsación los iguala todos, como dice la fila.
- **Settings > Time of day** y **Weather:** para las misiones, ponlos en **Runs** y en **Changes**.
- **Exit game** (primera página, al final) cierra el juego desde las gafas. Pregunta dos veces: pulsa A y, un momento después, otra vez A. El juego se cierra tal como está, así que guarda antes.

Estos tenían una fila y ahora están en el lanzador, que explica cada uno, y en los archivos como antes:

- **Imagen:** fondo sin deformar, más relieve a lo lejos, fondo lejano plano, qué sigue el centro, parte de arriba de la vista, tamaño de la imagen y ensanchar al girar. «Fondo sin deformar» (`stereo_whole`) mantiene la forma de lo que hay detrás de las cosas cercanas, y su modo de bordes limpios quita además el contorno claro de la gente, las manos y el pelo, para poder subir otra vez la profundidad (se nota más desde una fuerza de 0,4). Con `clean_eye` encendido, con las gafas se vio mejor apagado. Apagado, `stereo_smooth` y `stereo_steady` en `vivr_host.toml` («Bordes tranquilos» y «Bordes quietos» en el lanzador) calman el parpadeo de los bordes; encendido, no hacen nada. «Tamaño de la imagen» es para cuando el mundo se mueve contigo o contra ti al girar la cabeza. «Ensanchar al girar» es para ver menos negro en el borde, y solo en los giros que lo necesitan (`square_turn_need = false` en `vivr_host.toml`: en todos).
- **Pantallas y HUD:** lo que ves en las gafas, el HUD en su panel, seguir tu mirada, escenas en 3D, distancia y ancho de la pantalla plana, el sitio del radar en el salpicadero, ocultar la mira del juego, cerraduras y puentes en el panel y la rueda de armas en 3D.
- **Vehículos:** altura según el volante, manos sujetas al volante, las dos manos en el volante, torso atrás, recordar los asientos, subir y bajar, el giro hacia la puerta, la escena de los choques y solo las manos en la cerradura.
- **A pie y en el aire:** mirar atrás, mirar alrededor al correr, la palanca derecha en tercera persona y girar con el paracaídas.
- **Manos y armas:** altura y largo del brazo, quitar el temblor, retroceso, opacidad y tamaño del punto, mira telescópica y sus aumentos.
- **Mandos:** vibración, cada arma la suya, zona muerta, con qué se abre este menú, jugar con él abierto y luces de ayuda.

Lo que ya habías elegido en el menú sigue igual. El lanzador cambia lo del mod (lo de `vivr.toml`) con el juego cerrado, y lo del host en cualquier momento.

Los ajustes que nadie cambia mientras juega tampoco tienen fila: en `vivr_host.toml`, `clean_eye` (un ojo ve la imagen del juego tal cual y el otro lleva toda la profundidad), `stereo_held` (la profundidad del arma que llevas, o ninguna mientras apuntas), `fps_lock`, `delay_frames`, `predict_ms`, `stereo_smooth` y `stereo_steady`; en `vivr.toml`, las líneas `third_*`, `sharp` (sin efectos de cámara), `no_spread`, `body_lean`, `turn_body`, `turn_angle`, `strafe`, `head_hide`, `head_position`, `camera_lead`, `mag_drops`, `mag_show`, `reload_sounds`, `gun_fingers` y `gun_on_back`. Casi todos están también en el lanzador. Si habías cambiado en el menú uno de los de la segunda lista, está en `settings.toml`, que es el que manda: cámbialo ahí. La tercera persona y las escenas en 3D necesitan `head_position` y `camera_lead` encendidos, como vienen.

«Fondo lejano plano» de momento solo está compilado: aún no se ha probado con unas gafas.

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
| Stick derecho | Girar (suave, a la velocidad de menú VR > **On foot** > **Turn speed**, o a saltos si lo pones ahí). Hacia atrás: media vuelta («Mirar atrás» en el lanzador) |
| Gatillo derecho | Disparar (RT) |
| Gatillo izquierdo | Apuntar (LT) |
| A, X, Y | A, X, Y del mando (X e Y están en el mando izquierdo) |
| B | Tiempo bala (el L3+R3 del juego); se apaga con `b_bullet_time = false` en `vivr_host.toml`. Ningún botón te agacha: agáchate de verdad |
| Apretar el stick izquierdo | L3 |
| Apretar y soltar el stick derecho | R3 |
| Botón de menú (mano izquierda) | Start (menú de pausa), al soltarlo. **Mantenido medio segundo: el menú VR** |
| Stick derecho apretado e inclinado | Cruceta (arriba: teléfono). Con el izquierdo sigues andando |
| Stick derecho apretado + botón de menú | Vista / Atrás (mapa) |
| Stick derecho apretado e inclinado hacia abajo | Un toque: el radar y las barras. Mantenido: los marcadores del juego en el mundo, cada uno encima de su sitio. Mira uno para ver sus datos; el gatillo derecho lo fija como destino y el botón de menú lo enseña en el mapa |
| Agarre izquierdo mantenido, a pie | Rueda de armas (LB), salvo en el cinturón (cargador) |
| Stick derecho apretado + agarre derecho | Cubrirse y salir de la cobertura (RB) |
| Gatillo izquierdo + agarre derecho, sin armas | Agarrar a la persona que tienes delante; suelta los dos para dejarla ir |
| Agarres, en el menú de pausa | Pestaña anterior / siguiente |
| **Los dos sticks apretados medio segundo** | **Menú VR** |
| Agarres | Sacar y guardar las armas del cuerpo (fundas), coger cosas, subir escaleras |

- **Rueda de armas:** mantén cerrado el agarre izquierdo y señala lo que quieras con el stick derecho; el agarre derecho cambia entre armas y artículos. Al abrir la mano izquierda te lo quedas. En el cinturón el agarre coge un cargador.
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

Los de este proyecto están en el README, en [Status](../README.md#status) y en [Troubleshooting](../README.md#troubleshooting).

## Si algo va mal

| Problema | Prueba esto |
|---|---|
| No se ve nada en las gafas | Ponte las gafas y conéctalas con Steam Link antes de abrir el juego. Comprueba que SteamVR es el runtime de OpenXR activo (ajustes de SteamVR) y que `vivr_host.dll` está en la carpeta de mods del emulador. |
| Los mandos no hacen nada | Ten las gafas puestas y cierra el menú de Steam: con él abierto el juego se ve pero no recibe los mandos. En VODKA, puede que el emulador lea los mandos con `SDL3.dll`: ábrelo con el lanzador o con `play_vr_vodka.cmd`, o define la variable de entorno `LARP_SDL=0` (VODKA 0.7.7 o posterior), o saca `SDL3.dll` de la carpeta de VODKA. |
| La imagen tiembla o se ve doble | Apaga la generación de fotogramas en el emulador (F10). |
| Todo parece demasiado grande o con zoom | Menú VR > **Picture** > **3D depth** (necesita DLSS como escalador del emulador). Si el mundo se mueve contigo o contra ti al girar la cabeza: «Tamaño de la imagen» en el lanzador. |
| La imagen se ve blanda, o los extremos quedan negros | Menú VR > **Picture** > **Width of the view**: bájalo para una imagen más nítida; por debajo de 1.00 los extremos quedan negros. |
| En un vehículo miras por la parte de arriba del parabrisas | Menú VR > **Driving** > **Seat height**: bájalo y después recentra. |
| Las manos o el cuerpo no te cuadran | Menú VR > **Settings** > **Calibrate**, y luego ajusta «Largo del brazo» en el lanzador con una cinta métrica. |
| La vista mira hacia otro lado | Menú VR > **Recenter**, o Num 5. |
| Te mareas | Menú VR > **On foot** > **Turn speed**: **Slow** (giro lento), o **Turn**: giro a saltos. Menú VR > **Driving** > **Steady ride**: **High**. Ten los fotogramas por segundo del juego tan altos como puedas. |
| El juego se ha cerrado | Guarda `vivr_host.log` y `vivr.log` (mira abajo). |

Hay más, visto en el montaje de este proyecto, en el apartado [Troubleshooting](../README.md#troubleshooting) del README.

**Avisos de fallos:** guarda los dos registros, `vivr_host.log` (en la carpeta de mods) y `vivr.log` (en la carpeta de mods o en `<juego>\mods\`), quita tu nombre de usuario de las rutas que tengan y cuenta el fallo en el repositorio de este proyecto. No mandes los fallos de este proyecto a los avisos del mod original: sus autores no mantienen esta versión.
