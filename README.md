# RustClip

Alternativa ligera a Medal.tv, hecha en Rust para Windows. Graba **solo la ventana del juego** (en ventana, sin bordes o pantalla completa), guarda los últimos segundos o minutos con una tecla y trae su propia biblioteca para recortar, compartir y organizar los clips.

## Instalar
Descarga la última versión desde [Releases](../../releases):

- **`RustClip-Setup-x.y.z.exe`**: instalador (sin permisos de administrador). Descarga FFmpeg solo, crea accesos directos y, si quieres, arranca con Windows en la bandeja.
- **`RustClip-x.y.z-portable.zip`**: sin instalación. Descomprime, ejecuta `instalar-ffmpeg.bat` una vez y abre `rustclip.exe`.

Requisitos: Windows 10/11 (versión 1903 o posterior) con WebView2 (ya viene con Windows 11 y con Edge) y, para el mejor rendimiento, una GPU NVIDIA, AMD o Intel (también funciona con el procesador).

> El ejecutable no está firmado digitalmente, así que Windows SmartScreen puede avisar la primera vez («Más información» → «Ejecutar de todos modos»).

## Qué hace
- **Clip con tecla** (F8): guarda los últimos 15 s – 30 min del juego. Hasta 1 min el buffer va en RAM; más, en disco.
- **Sesiones**: graba la partida entera desde que abres el juego hasta que lo cierras. F8 deja marcadores en la barra del vídeo y F10 guarda la sesión y empieza otra.
- **Solo el juego**: detecta Steam, Epic, Riot, Xbox, FiveM y pantalla completa; el resto se marca con F9 o en Ajustes. Con el juego cerrado no graba nada.
- **Audio en pistas separadas**: Mezcla, Juego, Sistema y Micro, con supresión de ruido, volumen y sensibilidad del micro y push to talk.
- **Calidad**: presets 480p·15, 720p·30, 1080p·60 o personalizada; codificador automático (NVENC, AMF, QuickSync o x264).
- **Biblioteca**: clips por juego y fecha, favoritos, selección múltiple, editor con recorte, regla de tiempo y control de pistas.
- **Compartir**: copia para Discord (menos de 10 MB) o enlace.
- Avisos con sonido y notificación, tema claro/oscuro, colores y luz de grabación personalizables.

## Si algo falla
Ajustes → Guardado y enlaces → **Crear informe**. Genera `informe-rustclip.txt` (sin rutas personales) para adjuntarlo en un [issue](../../issues). Los errores también se guardan en `rustclip.log`.

## Compilar
Rust estable. En Windows: `cargo build --release`. Desde Linux: target `x86_64-pc-windows-gnu` con mingw-w64. `WebView2Loader.dll` (del crate `webview2-com-sys`) va junto al exe. El instalador se genera con NSIS: `makensis installer/rustclip.nsi`.

Detalles técnicos: captura con Windows Graphics Capture (`gfxcapture` de FFmpeg), audio por WASAPI (loopback por proceso), interfaz en WebView2 servida por un servidor local con token.
