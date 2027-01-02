# Protocolo de pose VR (VRP1, VRG1 y VRH1)

Bloques de memoria compartida entre `vivr_host.dll` (la parte de las gafas, que Darner
carga desde `%LOCALAPPDATA%\darner\mods`) y el mod `vivr` (la parte del juego). Los tres los
**crea el host** cuando Darner hace su ventana de imagen. Como el juego corre dentro del proceso
de Darner, el mod los abre con `OpenFileMappingW` + `MapViewOfFile` (resueltos con
`viper::host::resolve_proc`).

Los tres usan un seqlock. Escritura: `seq += 1` (impar) → campos → `seq += 1` (par). Lectura: leer
`seq`, si es impar reintentar; leer campos; releer `seq` y descartar si cambió.

## VRP1: la pose de la cabeza (`Local\ViperVrPose`, 128 bytes)

Lo **escribe** el host en cada fotograma de las gafas (72 a 120 por segundo) y lo **lee** el mod
en cada llamada del hook.

| Offset | Tipo     | Campo        | Notas |
|-------:|----------|--------------|-------|
| 0      | u32      | magic        | `0x31505256` ("VRP1") |
| 4      | u32      | version      | 1 |
| 8      | u32      | seq          | seqlock; par y distinto de 0 cuando hay pose. Identifica la pose |
| 12     | u32      | flags        | bit0 orientación válida, bit1 posición válida, bit2 AER activo (sin uso), bit3 FOV válido |
| 16     | u64      | time_us      | microsegundos desde que empezó la sesión de las gafas |
| 24     | f32 x4   | orient       | cuaternión OpenXR (x, y, z, w): +X derecha, +Y arriba, -Z delante |
| 40     | f32 x3   | pos          | metros, espacio LOCAL de OpenXR |
| 52     | f32      | ipd          | metros |
| 56     | f32 x4   | fov_left     | campo de visión con que debe dibujar el juego: angleLeft, angleRight, angleUp, angleDown (radianes). El mod usa `angleUp - angleDown` como FOV vertical (entre 60 y 120 grados). Desde vivr 0.9.190 también usa los horizontales: la forma de la vista es (tan angleRight - tan angleLeft) / (tan angleUp - tan angleDown). El host 0.5.51 pide una más estrecha que 16:9 con `square_view`; con 16:9 (hosts anteriores, o cuando no procede) el mod deja la del juego. El host 0.5.52 la ensancha un momento, también por encima de 16:9, mientras la cabeza gira rápido (`square_turn_ms`); el mod la acepta hasta 2,6 desde vivr 0.9.191. Con `lens_view` (host 0.5.107, vivr 0.9.203) son los ángulos de verdad del ojo izquierdo, distintos a cada lado; el FOV vertical es entonces 2·atan((tan angleUp - tan angleDown) / 2), que con ángulos iguales da lo de siempre |
| 72     | f32 x4   | fov_right    | igual que fov_left; con `lens_view` (host 0.5.107), lo mismo en el espejo (el mod solo lee fov_left) |
| 88     | u32      | eye          | 0 (reservado para AER) |
| 92     | u32      | frame        | contador de fotogramas de las gafas |
| 96     | u32      | lock_period  | (host 0.5.38) periodo del límite de imágenes, en µs; 0: sin límite. Los campos 96 a 111 van fuera del contador `seq` |
| 100    | i32      | lock_held    | cuánto esperó la última presentación, en µs; negativo: llegó tarde |
| 104    | u32      | lock_count   | presentaciones con el límite puesto |
| 108    | u32      | pose_age     | antigüedad de la pose de la última imagen al enviarla a las gafas, en µs; 0: sin dato |
| 112    | 16 bytes | reservado    | a cero |

Si `seq` no cambia en 500 ms, o falta el bit0, el mod considera que no hay gafas.

Conversión a ejes del juego (x derecha, y delante, z arriba): `game = (x, -z, y)`.

## VRG1: lo que hizo el mod (`Local\ViperVrGame`, 64 bytes)

Lo **escribe** el mod (v0.3 o posterior) cada vez que gira la cámara y lo **lee** el host en cada
`Present` de Darner. Con esto el host enseña cada imagen del juego con la pose de cabeza con que
se dibujó, y pasa a pantalla plana cuando el mod no está girando la cámara con la cabeza.

| Offset | Tipo     | Campo        | Notas |
|-------:|----------|--------------|-------|
| 0      | u32      | magic        | `0x31475256` ("VRG1"), lo pone el host |
| 4      | u32      | version      | 15 (desde la 15, el bit 23 del offset 56; desde la 14, su bit 22; desde la 13, el bit 21 del offset 56; desde la 12, la marca "WIRE" del offset 48; desde la 11, la marca "KEYS" del offset 48; desde la 10, el bit 20 del offset 56; desde la 9, su bit 19; desde la 8, su bit 18; desde la 7, su bit 17; desde la 6, sus bits 14 a 16; desde la 5, el bit 13; la 4 fue de una prueba retirada, con los bits 10 a 12 de ese offset; desde la 2 el host gira la palanca izquierda con el ángulo del offset 44; con la 1 el mod no lo pide. Desde la 3 toca la bocina que se le pide en el offset 56; con una anterior el mod no la pide) |
| 8      | u32      | seq          | seqlock |
| 12     | u32      | flags        | bit0: la cámara del mod está en pantalla y esta llamada la giró con una pose de las gafas; bit 1 (valor 2) GAME_STRAFE: a pie, con un arma en la mano y el stick de lado o hacia atrás; el host mantiene el gatillo izquierdo (apuntar) mientras esté puesto y las llamadas del mod sigan llegando (caduca a los 300 ms). bit 2 (valor 4) GAME_SNAP (mod 0.9.26, host 0.4.3): giro por pasos; mientras esté puesto (y las llamadas sigan llegando, 300 ms) el host no da al juego el empuje lateral de la palanca derecha de los mandos y le da `turn_rx` en su lugar; lo usa también el giro suave a velocidad propia (`turn_rate`), solo mientras gira. Bits 3 y 4 (valores 8 y 16) GAME_HOLSTER_L / GAME_HOLSTER_R (mod 0.9.61, host 0.5.1): la mano izquierda / derecha está en una funda del cuerpo (holster.rs); el host no da al juego ese agarre como LB/RB (retrasa 80 ms cada pulsación del agarre de los mandos para saberlo) y hace vibrar el mando al entrar. Bit 5 (valor 32) GAME_ON_FOOT (mod 0.9.87, host 0.5.4): VR encendido, el jugador va a pie (no en vehículo) y el menú VR está cerrado; con `move_dir = hand` en el host (y las llamadas del mod llegando, 300 ms) el host gira la palanca izquierda de los mandos Quest (no la de un mando de Xbox) por d = yaw de la mano izquierda - yaw de la cabeza (sobre +Y, positivo a la izquierda), para que empujar hacia delante lleve hacia donde apunta la mano izquierda. El mod lo quita en cualquier otro caso y al apagar VR. El menú VR no usa un bit: usa el contador del offset 60. Bit 6 (valor 64) GAME_FADE: el mod cambia la vista de sitio de golpe, ahora o hace un momento (dura 320 ms); la primera imagen cuya cámara salta sale oscurecida y se aclara en 160 ms (blink.rs; un host anterior no hace nada). Bit 7 GAME_ROOM_STEP: el empuje de los offsets 44 y 48. Bit 8: en un vehículo. Bit 9 GAME_FISTS: a pie con las manos vacías; junto con el bit 26 GAME_NO_FIRE (mod 0.9.204, host 0.5.111) no son puños sino un cuchillo o un bate en la mano derecha: solo ella golpea, con su gatillo apretado y un movimiento rápido (X para el juego), y el juego no recibe el gatillo derecho (un host anterior los toma por puños y golpea igual). Bit 10 GAME_PHONE (mod 0.9.164, host 0.5.32): móvil fuera; la palanca derecha es la cruceta y B es B. Bit 11 GAME_RB (0.9.166, 0.5.33): nadando o con comida en la mano; el agarre derecho llega como RB aunque `right_grip = false`. Bit 12 GAME_USING (0.9.167, 0.5.34): a pie usando algo (un cajero); los botones son los del juego. Bit 13 GAME_NO_B (0.9.168, 0.5.36): el móvil está saliendo o guardándose (desde su último paso atrás, no solo desde que la mano lo baja); el juego no recibe B, ni entonces ni después.; bits 16 a 23 (mod 0.9.174, host 0.5.37): el último disparo, bits 16-18 cuenta, 19-22 tipo de arma, 23 la mano izquierda la sujeta. Bit 29 (valor 536870912) GAME_WHEEL (mod 0.9.188, host 0.5.49): la rueda de armas está abierta sobre la vista 3D (la cámara del mod está apagada y el mod pone su vista en cada fotograma); el host deja ver el centro del panel aunque `ui_hide_reticle` esté puesto. Bit 30 (valor 1073741824) GAME_AT_WHEEL (mod 0.9.192, host 0.5.63): el jugador conduce un coche y el mando izquierdo está donde el volante; si su agarre se cierra ahí coge el volante (el host no da ese agarre al mod: `grip` 0 en VRH1), y si no, la pistola. Bit 31 (valor 2147483648) GAME_SCENE (mod 0.9.200, host 0.5.104): una escena del juego se ve alrededor de la cabeza (`scenes_3d`); la cámara es la de la escena y la mirada, la de las gafas. Solo van con él los bits 0 y 25; el host no tapa el centro del panel y no junta en los dos ojos planos distintos |
| 16     | u32      | applied_seq  | el `seq` de VRP1 de la pose aplicada (0: ninguna) |
| 20     | u32      | calls        | cuenta las llamadas que giraron la cámara |
| 24     | f32      | fov_deg      | FOV vertical puesto a la cámara, en grados |
| 28     | i32      | turn_rx      | con GAME_SNAP: empuje lateral de la palanca derecha que debe ver el juego (-32767 izquierda a 32767 derecha) |
| 44     | i32      | paso x       | con el bit 7: empuje lateral de la palanca izquierda (-32767 a 32767) |
| 48     | i32      | paso y       | con el bit 7: empuje hacia delante |
| 44     | f32      | walk_turn    | (versión 2) con el bit 7 a 0 y la marca del offset 48: a pie, el ángulo en radianes, positivo a la izquierda, que el host gira la palanca izquierda que ve el juego, sea de un mando de Xbox, del de la red o de los de las gafas (modo Gamepad, `pad_look`). El host no gira nada si no es un número finito, con un menú abierto, en pausa, sin el bit 5 o si `calls` no cambia en 300 ms |
| 48     | u32      | marca        | (versión 2) `0x4B4C4157` ("WALK"): el offset 44 es `walk_turn`. El mod no pide a la vez un paso (bit 7) y un giro |
| 44     | 2 x i16  | palanca llave | (versión 11) con el bit 7 a 0 y la marca "KEYS" en el offset 48: el empuje de la palanca derecha que debe ver el juego mientras el jugador copia la llave de un coche con el móvil en su mano (`key_by_hand`): mitad baja x (a la derecha), mitad alta y (arriba), -32767 a 32767. El host no lo da si una palanca derecha de verdad está empujada (un cuarto), con un menú abierto, en pausa, sin el bit 5 o si `calls` no cambia en 300 ms. El mod solo lo pide a un host de la versión 11 |
| 48     | u32      | marca        | (versión 11) `0x5359454B` ("KEYS"): el offset 44 es ese empuje. Nunca a la vez que un paso o un giro |
| 44     | 2 x i16  | palancas puente | (versión 12) con el bit 7 a 0 y la marca "WIRE" en el offset 48: el empuje de la palanca derecha, como con "KEYS", mientras el jugador junta con sus manos los dos cables del puente eléctrico de un coche (`wires_by_hand`); la palanca izquierda recibe el mismo con la x al revés, porque el juego quiere las dos, una hacia la otra. El host no lo da si una palanca de verdad está empujada (un cuarto), con un menú abierto, en pausa, con el bit 5 puesto (a pie) o si `calls` no cambia en 300 ms. El mod solo lo pide a un host de la versión 12 |
| 48     | u32      | marca        | (versión 12) `0x45524957` ("WIRE"): el offset 44 es ese empuje. Nunca a la vez que los anteriores. Mientras los cables cuelgan bajo el volante, los bits 3 y 4 de flags (GAME_HOLSTER_L/R) dicen además qué mano está junto a uno o lo lleva |
| 52     | u32      | ojo          | el ojo al que el mod movió la cámara del fotograma (0 ninguno, 1 izquierdo, 2 derecho); lo escribe el gancho del viewport, fuera del seqlock |
| 56     | u32      | en pausa     | Bit 0: 1 con el menú o el mapa del juego abierto (mod 0.9.161, host 0.5.31). Bit 13 (versión 5): el menú VR del mod está cargado y se abre con el mando, con VR encendido o no; el host no da entonces al juego el botón Menú mantenido, tampoco antes de entrar en VR. Un mod anterior lo deja a 0. Bits 14 y 15 (versión 6: un mod anterior los deja a 0 y un host anterior no los mira): a pie, con un arma de fuego en la mano; y además el ojo está en su mira (scope.rs, `Sights`; se quita 250 ms después de bajarla). Los usa `stereo_held`; el host solo los cree mientras las llamadas del mod siguen llegando (300 ms). Bit 16 (versión 6): el motor del vehículo del jugador está parado; `steer_calm` deja entonces la palanca izquierda como está (puente eléctrico). Bit 17 (versión 7: un mod anterior lo deja a 0 y un host anterior no lo mira): el jugador abre la cerradura de un vehículo, copia su llave con el móvil o le hace el puente, o está sentado en él con el motor aún sin arrancar (minigame.rs; se quita 1 s después de acabar); con `ui_games` el host deja entonces el panel entero, sin el hueco del centro y con el radar en su sitio. Bit 18 (versión 8: un mod anterior lo deja a 0 y un host anterior no lo mira): el juego quiere agachar al jugador por una B que se pulsó mientras se guardaba el móvil (phoneleave.rs); el host da al juego una pulsación de B de 120 ms cada vez que el bit se pone, que lo deshace. Bit 19 (versión 9: un mod anterior lo deja a 0 y un host anterior no lo mira): mientras el menú VR está abierto (offset 60) solo se queda con la cruceta, A, B, Menú y View, y el host da lo demás al juego (`menu_walk`); con el menú cerrado no dice nada. Sin él, o con mandos sin cruceta, el juego recibe el mando en reposo. Bit 20 (versión 10: un mod anterior lo deja a 0 y un host anterior no lo mira): a pie, el arma de fuego de la mano tiene balas y `first_shot_fast` está puesto; el host da al juego el gatillo derecho de los mandos a fondo desde un quinto de su recorrido, hasta que vuelve a menos de un décimo o baja de la mitad tras haberla pasado (padmap.rs, `LightPull`); no lo hace en pausa, con un menú abierto, sin bala en la recámara, con el móvil, usando algo ni con el botón LB de la rueda de armas. Bit 21 (versión 13: un mod anterior lo deja a 0 y un host anterior no lo mira): la imagen ha de estar en negro mientras siga puesto (`veh_out_dark`: salir de un vehículo volcado o despedido); el host la oscurece en 0,2 s y la devuelve en 0,3 s, no lo cree en pausa ni cuando las llamadas del mod se paran (300 ms), y nunca pasa de 7 s. Bit 22 (versión 14: un mod anterior lo deja a 0 y un host anterior no lo mira): cambia con cada disparo del jugador; con `first_shot_fast` el host mantiene un toque corto del gatillo derecho hasta que cambia, 0,35 s como mucho (padmap.rs, `Tap`). Bit 23 (versión 15: un mod anterior lo deja a 0 y un host anterior no lo mira): el jugador ha cerrado el agarre en la manija de un coche (`grab_by_hand`, carhandle.rs); el host da al juego una pulsación de Y (subir a un vehículo) de 120 ms cada vez que el bit se pone, a pie y fuera de los menús. Los bits 10 a 12 no se usan. Bits 8 y 9: reservados, el mod los escribe a 0. Durante un tiempo (VRG1 versión 3, ajuste `wheel_horn`, retirado) pedían la bocina al host: 1 la mano izquierda, 2 la derecha. La versión no cambió al retirarla: un mod de entonces puede seguir escribiéndolos con este host, que los ignora, y un host de entonces con este mod nunca los ve puestos. No se reutilizan sin subir la versión. |
| 60     | u32      | menú VR      | contador que cambia mientras el menú VR está abierto; el juego recibe entonces el mando en reposo, salvo con el bit 19 del offset 56 |

Lo que no sale en la tabla está reservado.

Si `calls` no cambia en 500 ms, el host considera que el mod no está girando la cámara.

El host guarda lo leído en cada `Present` y a la imagen que se presenta le asigna lo que leyó
`delay_frames` presentaciones antes (ajuste del host): es lo que tarda el juego en enseñar lo que
el mod giró.

## VRH1: las manos (`Local\ViperVrHands`, 128 bytes)

Lo **escribe** el host (0.3 o posterior) en cada fotograma de las gafas, con la posicion de agarre
("grip pose" de OpenXR) de cada mando Touch, y lo **lee** el mod (0.7.1 o posterior) en cada
llamada del hook para llevar las manos del personaje a los mandos.

| Offset | Tipo     | Campo        | Notas |
|-------:|----------|--------------|-------|
| 0      | u32      | magic        | `0x31485256` ("VRH1") |
| 4      | u32      | version      | 2 (desde la 2, el bit 7 de flags) |
| 8      | u32      | seq          | seqlock |
| 12     | u32      | flags        | Bit 7 (versión 2): el botón Menú se ha mantenido medio segundo y el host no lo da al juego; el mod abre su menú al verlo, sin contar él el tiempo, y el bit sigue puesto al menos 1 s. Con un host anterior cuenta el mod con el bit 30. Bit 6 (un host anterior lo deja a 0, y el menú se queda entonces con todo el mando): lo que el jugador tiene en las manos tiene cruceta, los mandos de Steam Frame con su propia disposición o un mando de verdad sin otros mandos en uso (`menu_walk`). Por lo demás, mano izquierda en los bits 0-7, derecha en los bits 8-15: bit0 orientacion valida, bit1 posicion valida, bit2 el mando se esta viendo ahora (si no, las gafas lo estiman). Bit 16 (host 0.4.3): la palanca derecha esta en 112. Bit 20 (valor 1048576, host 0.5.77, mod 0.9.193): la mano izquierda tiene cogido el volante (su `grip` llega a 0); el mod guarda la pistola que llevara en ella. Bits 22 a 28 (host con `padmap::NAV_*`, mod con `vrmenu.rs` `PAD_*`; un host anterior los deja a 0): lo que hace un mando Xbox de verdad en el menu VR del mod: 22 arriba, 23 abajo, 24 izquierda, 25 derecha (palanca izquierda o cruceta), 26 A, 27 B, 28 las dos palancas hundidas (L3+R3). Bit 29, del mismo mando: LB pulsado (la rueda de armas del juego, cuyo reloj lento no es un choque; `slowmo.rs`), no mueve nada en el menu. Bit 30: el boton Menu (Start) esta pulsado, en los mandos o en un mando de verdad, y abre y cierra el menu VR (`menu_open` del host, que es el unico que tiene ese ajuste). Bit 31: las dos palancas no lo abren (`menu_open = "button"`), tampoco las de los mandos. El host los escribe tambien sin mandos Touch, y en cada fotograma mientras alguno este puesto; el mod solo los cree si `seq` ha cambiado en los ultimos 500 ms |
| 16     | u64      | time_us      | microsegundos desde que empezo la sesion de las gafas |
| 24     | u32      | head_seq     | el `seq` de VRP1 publicado en el mismo fotograma |
| 28     | u32      | frame        | contador de fotogramas de las gafas |
| 32     | 40 bytes | izquierda    | ver abajo |
| 72     | 40 bytes | derecha      | ver abajo |
| 112    | f32 x2   | palanca derecha | x (derecha +), y (delante +), de -1 a 1, sin zona muerta; valida con el bit 16 de flags (host 0.4.3). La lee el mod para el giro por pasos |
| 120    | 8 bytes  | reservado    | a cero |

Cada mano (40 bytes): `orient` f32 x4 (cuaternion OpenXR x, y, z, w), `pos` f32 x3 (metros, el
mismo espacio LOCAL que la cabeza de VRP1 y para el mismo instante), `trigger` f32 (gatillo, 0 a
1), `grip` f32 (agarre, 0 a 1), y un u32 con los botones, válido con el bit 17 de flags (`BTN_*` y
`TOUCH_*` en el `shm.rs` del host). En la palabra de la mano derecha, el bit 4 (valor 16) dice que su
botón superior, el RB del juego, está pulsado: solo en los mandos de Steam Frame, y 0 con un host
anterior. El mod solo lo usa para su registro de los escaneos de WAiNK (`phoneready.rs`).

Si `seq` no cambia en 500 ms, o a una mano le faltan los bits 0 y 1, el mod deja ese brazo a la
animacion del juego. El mod usa la mano respecto a la cabeza (`pos` de la mano menos `pos` de
VRP1), girada igual que gira la camara, y la pone a esa distancia de la camara del juego.

## VRC1: la cámara de cada fotograma (`Local\VivrCam1`, 784 bytes, versión 3)

La **crea** el host (0.5.19 o posterior; desde 0.5.51 siempre, antes solo con `puredark`) y la **escribe** el
mod (0.9.143 o posterior) en cada fotograma que arma el juego. Cabecera de 16 bytes: 0 magic `0x31435256`
("VRC1"), 4 versión, 8 la cuenta más nueva. Luego 8 huecos de 96 bytes en 16 + (cuenta % 8) * 96:

| Offset | Tipo     | Campo   | Notas |
|-------:|----------|---------|-------|
| 0      | u32      | cuenta  | la misma que en VRG1; se escribe la última (0 mientras se rellena) |
| 4      | u32      | eye     | 0 ninguno, 1 izquierdo, 2 derecho |
| 8      | f32      | fov_deg | FOV vertical en grados |
| 12     | f32 x2   | near, far | metros |
| 20     | u32      | seq     | el `seq` de VRP1 de la pose con que se dibujó |
| 24     | f32 x16  | matriz  | filas derecha, delante, arriba, lugar (mundo, Z arriba) |
| 88     | f32      | aspect  | (versión 2, vivr 0.9.190, host 0.5.51) forma de la vista (ancho entre alto, en tangentes) si no es la de la imagen; 0: la de la imagen. La imagen llega entonces comprimida a lo ancho y el host la enseña con sus ángulos |
| 92     | i16 x2   | shift   | (versión 3, vivr 0.9.203, host 0.5.107) cuánto se apartó la vista del centro, en partes de 1/32767 de media imagen: la mitad baja, hacia arriba; la alta, hacia la derecha. El bit 0 va siempre a 1 y dice que el mod sabe hacerlo (no cuenta en el número). Los bordes están en las tangentes tx·(x ± 1) y ty·(y ± 1). 0: un mod de antes |

La versión 2 solo da uso a un campo reservado: un mod o un host de antes dejan el 88 a cero y la imagen
sigue siendo 16:9. La versión 3 hace lo mismo con el 92: el host solo pide la vista de cada ojo cuando ha visto
ese bit, y un host de antes no la pide nunca.

## VRR1: el volante visto en la profundidad (`Local\VivrRim1`, 576 bytes, versión 1)

Lo **crea** el host. Con `veh_eye_wheel`, el mod pide una mirada,
como mucho cada 0,7 s (las 16 primeras de cada coche, cada 0,2 s) y solo mientras el jugador está sentado al
volante de un coche cuyo modelo no se ha medido, y unas pocas más una vez en cada viaje, tras conducir un poco; el host busca el borde de arriba del volante en la profundidad de una imagen y contesta (`rimsee.rs`,
`eyewheel.rs`). Los lugares van en metros en los ejes del personaje (derecha, delante, arriba) desde su origen.

| Offset | Tipo   | Campo    | Escribe | Notas |
|-------:|--------|----------|---------|-------|
| 0      | u32    | magic    | host | `0x31525256` ("VRR1") |
| 4      | u32    | version  | host | 1 |
| 8      | u32    | pedida   | mod  | el número de la mirada pedida; 0: ninguna |
| 12     | u32    | contestada | host | el número de la última contestada; se escribe la última |
| 16     | u32    | qué      | host | 1 el volante, 2 se mira a un lado, 3 nada parecido, 4 ningún arco, 5 un arco que no es de volante |
| 20     | f32 x3 | arriba   | host | lo más alto del aro |
| 32     | f32    | techo    | host | la altura del techo; 1000: no se ve |
| 36     | f32 x2 | ancho, error | host | del arco visto |

Desde 64, 8 huecos de 64 bytes, en 64 + (cuenta % 8) * 64, que el mod rellena por fotograma solo mientras pide:

| Offset | Tipo   | Campo   | Notas |
|-------:|--------|---------|-------|
| 0      | u32    | cuenta  | la misma que en VRC1; se escribe la última (0 mientras se rellena) |
| 4      | f32 x3 | ojo     | el punto de los ojos del asiento (ejes del personaje): donde está sujeta la cámara, salvo mientras la vista aún va hacia el asiento |
| 16     | f32 x3 | movida  | lo que la imagen se apartó de ahí (mundo) |
| 28     | f32 x3 | delante | del personaje (mundo) |
| 40     | f32 x3 | arriba  | del personaje (mundo) |

## VRV1: qué enseñan las gafas (`Local\VivrView1`, 24 bytes)

Lo **crea y escribe** el host (0.5.31 o posterior) en cada fotograma de las gafas y lo **lee** `vivr_hud`
(0.2.3 o posterior), que solo encoge el HUD con la imagen alrededor de la cabeza.

| Offset | Tipo | Campo   | Notas |
|-------:|------|---------|-------|
| 0      | u32  | magic   | `0x31565256` ("VRV1") |
| 4      | u32  | version | 1 |
| 8      | u32  | around  | 1 imagen alrededor de la cabeza, 0 pantalla plana |
| 12     | u32  | reservado | a cero |
| 16     | u64  | tick    | `GetTickCount64` del último fotograma de las gafas |
