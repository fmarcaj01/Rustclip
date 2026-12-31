# RustClip 5

## Instalar
1. Cierra la versión anterior (clic derecho en el círculo rojo > Salir).
2. Descomprime esta carpeta. Si ya descargaste `ffmpeg.exe`, cópialo aquí; si no, ejecuta `instalar-ffmpeg.bat`.
3. Abre `rustclip.exe`. Se abre la app y empieza a vigilar juegos.

Los tres ficheros (`rustclip.exe`, `WebView2Loader.dll`, `ffmpeg.exe`) van juntos.

## Qué graba
- Solo la ventana del juego (en ventana, sin bordes o completa), aunque haya otras ventanas encima.
- Sin juego abierto no graba nada.
- El escritorio, solo si activas la opción en Ajustes (desactívala para volver a grabar juegos).
- Detecta solos los juegos de Steam, Riot, Epic, Xbox, FiveM y los que van a pantalla completa.
  El resto: pulsa F9 con el juego delante, o añádelo en Ajustes > Mis juegos.

## La app
- Cerrar la ventana no apaga el grabador (sigue en la bandeja).
- Editor: recortar, volumen por pista, quitar el audio y guardar una copia.
  La vista previa no sube de 100 %, la copia exportada sí.
- Teclas del editor: Espacio, I (inicio), O (fin), flechas.

## Si falla
Mira `rustclip.log` y `ffmpeg.log`, junto al .exe.

## Novedades de esta versión
- Supresión de ruido nueva: filtro de voz + puerta de ruido que se ajusta sola al volumen de tu micro. Se aplica al guardar.
- Sonido de aviso nuevo.
- Los clips se muestran por el nombre del juego y agrupados por día (el fichero conserva la fecha y hora para no repetirse).
- Compartir: "Copiar para Discord" (copia de menos de 10 MB al portapapeles, pegar con Ctrl+V) o "Crear enlace".
- Ajustes reorganizados en seis tarjetas iguales.

## Memoria
Con los ajustes por defecto, unos 150 MB son los 60 s de vídeo en memoria. Con 30 s y 12 Mbps serían unos 45 MB.
Con la ventana de la app abierta, Windows añade varios procesos WebView2: al cerrarla desaparecen.

El aviso en pantalla no se ve con juegos en pantalla completa exclusiva; con sin bordes sí. El sonido suena siempre.

## Novedades v6
- **Micrófono**: ajuste de *Volumen* (0-500 %) y *Sensibilidad* (afecta a la Supresión de ruido). Opción *Micro sin efectos de Windows* (modo raw): evita que Windows/el driver recorte tu voz antes de que llegue a RustClip. Si tu voz sigue saliendo a cachos, desactiva también "Mejoras de audio" del micro en Windows, NVIDIA Broadcast o Voice Clarity.
- **Selección múltiple**: círculo arriba a la izquierda de cada clip y en cada fecha (selecciona todos los de ese día). Ctrl+A, Esc, clic derecho → Borrar N clips.
- **Luz de "Grabando"** de color personalizable (Ajustes → Apariencia).
- **Carátula del juego** en la cabecera (Steam; requiere internet la primera vez).
- **Volumen del aviso** de clip guardado, con botón ▶ de prueba.

## v7
- Guardar clips seguidos ya no se atasca: un guardado a la vez, ffmpeg del guardado con prioridad baja y 2 hilos, RNNoise se ejecuta una sola vez (antes dos), la captura con prioridad alta.
- `rustclip.log` apunta cuánto tarda cada guardado ("clip guardado en X s"). Si algún clip vuelve a tardar, mándame ese log y `ffmpeg.log`.

## v8
- **Favoritos**: estrella en cada clip (y en el editor), clic derecho, y pestaña «Favoritos».
- **Editor**: regla con marcas de tiempo en la barra y marcadores de sesión (🚩): clic en uno y se seleccionan los minutos anteriores (Ajustes → Sesiones).
- **Duración del clip**: 15 s, 30 s, 1, 5, 10, 20 y 30 min. Hasta 1 minuto va en RAM; más, en disco (carpeta `buffer` junto al exe, se vacía al arrancar), unos 150 MB por minuto a 20 Mbps.
- **Sesión completa** (última opción): graba solo el juego, en disco, desde que se abre hasta que se cierra.
  - Empieza sola al abrir el juego (se puede desactivar), o con el botón «Iniciar sesión» (ventana o icono de la bandeja).
  - Tu tecla de clip (F8) deja un marcador en la barra del vídeo en vez de guardar un clip.
  - F10 (cambiable) guarda la sesión entera y empieza otra sin cerrar el juego.
  - Al cerrar el juego o pulsar «Parar» se guarda sola (con varias pistas de audio, como los clips).

## v9
- **Calidad**: presets 480p·15 fps, 720p·30 fps, 1080p·60 fps o Personalizada (resolución 480/720/1080 y fps 15/30/60). El bitrate se calcula solo: menos resolución o menos fps = archivos más pequeños (2, 6 y 20 Mbps en los tres presets). Solo se reduce, nunca se amplía por encima de la ventana del juego.
- **Codificador**: «Automático» elige el mejor que funcione en tu PC (NVIDIA → AMD → Intel → procesador). Puedes elegir otro a mano en Ajustes → Vídeo; solo salen los que funcionan.

## v10 (1.0.0) · registro de errores
- Todo error queda en `rustclip.log` (junto al programa) con fecha: fallos de ffmpeg, capturas que no arrancan, clips o sesiones que no se guardan, errores de la ventana y cierres inesperados (con su traza). Se rota solo al llegar a 1 MB (`rustclip.old.log`).
- **Ajustes → Guardado y enlaces → Crear informe**: genera `informe-rustclip.txt` con versión, codificadores que funcionan, ajustes y el final de los registros (tu carpeta de usuario se oculta). Es lo que hay que mandar si algo falla.

## v1.0.1
- Los atajos (clip, marcar juego, cortar sesión) ahora también se leen directamente del teclado, no solo por el aviso de Windows. Arregla los juegos que se ejecutan con más permisos o con anticheat (LoL).
- Ajustes → Atajos: «Ejecutar como administrador», por si aun así un juego no deja pasar las teclas.

## Actualizaciones automáticas (1.0.1)
- Al abrir la ventana se comprueba si hay un release nuevo en GitHub; si lo hay, pregunta si actualizar. En Ajustes hay botón «Buscar actualizaciones».
- Al actualizar: descarga el `*-portable.zip` del último release, cierra RustClip (guardando la sesión si hay una en curso), copia el exe nuevo y lo abre.

## v1.0.2
- Atajos: ahora se admiten los botones del ratón (central y laterales: `Mouse3`, `Mouse4`, `Mouse5`), todo el teclado numérico (`Num0`-`Num9`, `NumPlus`, `NumMinus`, `NumMul`, `NumDiv`, `NumDot`), Home, End, Insert, Delete, RePág, AvPág, flechas, ImprPant, Tab, Espacio, Enter, Bloq Mayús, F1-F24 (incluida F12) y más. Valen para todos los atajos, incluido push to talk.

## v1.0.3
- Atajos: junto a «Push to talk» y «Guardar sesión y empezar otra» hay una ✕ para quitar la tecla (queda «Sin tecla»; sin tecla de push to talk el micro no se silencia). «Guardar clip» y «Marcar ventana» no se pueden quitar, solo cambiar.

## v1.0.4
- Actualizador más robusto: el script que reabre la app ya no se lanza «desacoplado» (fallaba en algunos PCs), siempre intenta reabrir y deja `actualizar.log` junto al exe.

## v1.0.5
- Push to talk con dos botones: una segunda tecla opcional («Push to talk (2º botón)»); el micro suena si mantienes cualquiera de las dos.

## v1.0.6
- Idiomas: English, Español, Français, Deutsch y Русский (Ajustes → General). Por defecto el del sistema; si no se reconoce, inglés. Textos en `src/lang.tsv`.
- «Iniciar con Windows» dentro de la app: No / Sí / Sí, minimizado en la bandeja.
- README en inglés y español; licencia MIT.

## v1.0.7
- Pausa: «Pausar / reanudar grabación» en la bandeja y botón ⏸ junto al estado.
- Aviso si una grabación no arranca (a la 3.ª vez seguida).
- Límite de espacio y borrado de clips antiguos (Ajustes → Guardado y enlaces); los favoritos nunca se borran.
- Lista de programas ignorados editable.
- Codificadores HEVC opcionales (NVIDIA, AMD, Intel): archivos más pequeños. «Automático» sigue usando H.264.
- El desinstalador quita también «Iniciar con Windows», «Ejecutar como administrador» y restos del actualizador.

## v1.0.8
- Guardar un clip ya no frena la captura: las copias del buffer comparten los datos en vez de duplicarlos (menos tirones y unos 150 MB menos de pico de RAM al pulsar la tecla).
- La ventana ya no escribe el estado en disco 2 veces por segundo si no cambia nada, y el lector de teclas usa menos CPU.
- El editor carga solo los metadatos del vídeo al abrirlo (menos RAM en la ventana).

## v1.0.9
- Si la captura se corta sola (por ejemplo en el modo escritorio), `rustclip.log` ahora dice cuándo, con qué código y las últimas líneas de ffmpeg. Antes ese fallo era silencioso.

## v1.0.10
- Las sesiones (y el buffer) ya no se cortan al tabular: una ventana a pantalla completa que no es un juego (Discord, un navegador) no le quita el sitio al juego.
- Discord nunca se detecta como juego.
- Pantalla completa en el reproductor: botón, doble clic o tecla F; Esc para salir.
- El log apunta qué juego detecta y por qué termina cada captura. El informe incluye también el log anterior si se ha rotado.

## v1.0.11
- Ajustes por juego (Ajustes → Ajustes por juego): sesión completa, solo clips o no grabar, y duración del clip y calidad propias.

## v1.0.12
- Pestaña nueva «Ajustes personalizados»: lista de los juegos detectados, con nombre editable, borrado y un interruptor por juego (modo, duración, resolución, fps, audio y micrófono). Sustituye a las tarjetas «Ajustes por juego» y «Mis juegos».

## v1.0.14
- El sonido del editor lo reproduce ahora RustClip y no WebView2, para que Discord u OBS lo capten al compartir la ventana. El volumen por encima del 100% ya se oye al previsualizar.
