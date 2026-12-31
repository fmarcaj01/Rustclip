# RustClip

**English** · [Español](#español)

[![PyPI](https://img.shields.io/pypi/v/rustclip)](https://pypi.org/project/rustclip/) [![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)

A lightweight alternative to Medal.tv, written in Rust for Windows. It records **only the game window** (windowed, borderless or fullscreen) unless you turn on desktop recording, saves the last seconds or minutes with a hotkey, and comes with its own library to trim, share and organize your clips.

![Library / Biblioteca](docs/library.png)

<details><summary>More screenshots / Más capturas</summary>

![Settings / Ajustes](docs/settings.png)

![Favorites / Favoritos](docs/favorites.png)

</details>

## Install
### With pip (easiest)
```
pip install rustclip
rustclip-install
```
`rustclip-install` downloads the latest installer and opens it; afterwards the `rustclip` command launches the app.
Package on PyPI: <https://pypi.org/project/rustclip/>. If Windows says the command isn't recognized (the Python `Scripts` folder isn't on your PATH), run this instead: `python -c "import rustclip_pip; rustclip_pip.instalar()"`.

### Manually
Download the latest version from [Releases](../../releases):

- **`RustClip-Setup-x.y.z.exe`**: installer (no administrator rights needed). It downloads FFmpeg for you, creates shortcuts and can optionally start with Windows in the tray.
- **`RustClip-x.y.z-portable.zip`**: no installation. Unzip, run `instalar-ffmpeg.bat` once and open `rustclip.exe`.

Requirements: Windows 10/11 (version 1903 or later) with WebView2 (included in Windows 11 and Edge) and, for best performance, an NVIDIA, AMD or Intel GPU (it also works on the CPU).

> The executable is not code-signed, so Windows SmartScreen may warn you the first time (“More info” → “Run anyway”).

## Features
- **Clip hotkey** (F8): saves the last 15 s – 30 min of the game. Up to 1 min the buffer lives in RAM; longer ones go to disk.
- **Sessions**: records the whole match from game launch to close. F8 drops markers on the video bar and F10 saves the session and starts a new one.
- **Game only**: detects Steam, Epic, Riot, Xbox, FiveM and fullscreen games; anything else can be marked with F9 or added in the **Custom settings** tab. Nothing is recorded when no game is open (unless you choose to record the desktop).
- **Per-game settings**: the Custom settings tab lists the games it has detected; rename or remove them, and switch on their own settings: clips, full session or no recording, clip length, resolution, frame rate, audio and microphone. Switched off, a game follows the general settings.
- **Separate audio tracks**: Mix, Game, System and Mic, with noise suppression, mic volume and sensitivity, and push to talk (up to two keys or mouse buttons).
- **Quality**: 480p·15, 720p·30, 1080p·60 or custom presets; automatic H.264 encoder (NVENC, AMF, QuickSync or x264) and optional HEVC for smaller files.
- **Library**: clips by game and date, favorites, multi-select, a trimming editor with time ruler, track control and fullscreen (button, double-click or F).
- **Storage**: optional folder size limit and automatic deletion of old clips; favorites are never deleted.
- **Pause** recording at any time, and keep an ignore list of programs that are never treated as games.
- **Sharing**: Discord-ready copy (under 10 MB) or a link. The editor's sound is played by the app itself, so screen sharing its window can pick it up.
- **Languages**: English, Español, Français, Deutsch and Русский. It follows your system language by default; change it in Settings → General.
- **Start with Windows**, normal or minimized to the tray (Settings → General).
- Sound and on-screen notifications, light/dark theme, custom colors and recording light.

## Updating
The app tells you when a new version is out (Settings → **Check for updates**). If an update gets stuck, `actualizar.log` next to the exe says what happened.

## If something fails
Settings → Saving and links → **Create report**. It generates `informe-rustclip.txt` (without personal paths) that you can attach to an [issue](../../issues). Errors are also written to `rustclip.log`.

## Build
Stable Rust. On Windows: `cargo build --release`. From Linux: target `x86_64-pc-windows-gnu` with mingw-w64. `WebView2Loader.dll` (from the `webview2-com-sys` crate) goes next to the exe. The installer is built with NSIS: `makensis installer/rustclip.nsi`.

Technical notes: capture with Windows Graphics Capture (FFmpeg `gfxcapture`), audio through WASAPI (per-process loopback to record, shared-mode playback in the editor), UI in WebView2 served by a local server with a token. Translations live in `src/lang.tsv` (Spanish · English · French · German · Russian, one line each) — pull requests with fixes are welcome.

## pip package
`pip/` holds the `rustclip` PyPI package (it only downloads the installer from the latest release, so it doesn't need republishing for each version). To publish it: `cd pip && python -m build && twine upload dist/*`.

## Releasing a new version (maintainers)
1. Bump `version` in `Cargo.toml` and build.
2. Build the installer: `makensis -DVERSION=x.y.z installer/rustclip.nsi`.
3. Make the portable zip (`rustclip.exe`, `WebView2Loader.dll`, `instalar-ffmpeg.bat`, `README.md`, `LICENSE` inside a `RustClip` folder). **Its name must end in `-portable.zip`**: it is the file the auto-updater downloads.
4. On GitHub → Releases create the tag `vx.y.z` (same number) and upload both files. Anyone on an older version will see the prompt when opening the app.

## License
MIT — see [LICENSE](LICENSE).

---

<a id="español"></a>

# RustClip (Español)

[English](#rustclip) · **Español**

Alternativa ligera a Medal.tv, hecha en Rust para Windows. Graba **solo la ventana del juego** (en ventana, sin bordes o pantalla completa) salvo que actives la grabación del escritorio, guarda los últimos segundos o minutos con una tecla y trae su propia biblioteca para recortar, compartir y organizar los clips.

## Instalar
### Con pip (lo más fácil)
```
pip install rustclip
rustclip-install
```
`rustclip-install` descarga el último instalador y lo abre; después, el comando `rustclip` abre la app.
Paquete en PyPI: <https://pypi.org/project/rustclip/>. Si Windows dice que el comando no se reconoce (la carpeta `Scripts` de Python no está en el PATH), usa esto: `python -c "import rustclip_pip; rustclip_pip.instalar()"`.

### A mano
Descarga la última versión desde [Releases](../../releases):

- **`RustClip-Setup-x.y.z.exe`**: instalador (sin permisos de administrador). Descarga FFmpeg solo, crea accesos directos y, si quieres, arranca con Windows en la bandeja.
- **`RustClip-x.y.z-portable.zip`**: sin instalación. Descomprime, ejecuta `instalar-ffmpeg.bat` una vez y abre `rustclip.exe`.

Requisitos: Windows 10/11 (versión 1903 o posterior) con WebView2 (ya viene con Windows 11 y con Edge) y, para el mejor rendimiento, una GPU NVIDIA, AMD o Intel (también funciona con el procesador).

> El ejecutable no está firmado digitalmente, así que Windows SmartScreen puede avisar la primera vez («Más información» → «Ejecutar de todos modos»).

## Qué hace
- **Clip con tecla** (F8): guarda los últimos 15 s – 30 min del juego. Hasta 1 min el buffer va en RAM; más, en disco.
- **Sesiones**: graba la partida entera desde que abres el juego hasta que lo cierras. F8 deja marcadores en la barra del vídeo y F10 guarda la sesión y empieza otra.
- **Solo el juego**: detecta Steam, Epic, Riot, Xbox, FiveM y pantalla completa; el resto se marca con F9 o se añade en la pestaña **Ajustes personalizados**. Con el juego cerrado no graba nada (salvo que elijas grabar el escritorio).
- **Ajustes por juego**: la pestaña Ajustes personalizados muestra los juegos detectados; puedes renombrarlos o borrarlos y activarles ajustes propios: clips, sesión completa o no grabar, duración del clip, resolución, fotogramas, audio y micrófono. Con el interruptor apagado, el juego usa los ajustes generales.
- **Audio en pistas separadas**: Mezcla, Juego, Sistema y Micro, con supresión de ruido, volumen y sensibilidad del micro y push to talk.
- **Calidad**: presets 480p·15, 720p·30, 1080p·60 o personalizada; codificador H.264 automático (NVENC, AMF, QuickSync o x264) y HEVC opcional para archivos más pequeños.
- **Biblioteca**: clips por juego y fecha, favoritos, selección múltiple, editor con recorte, regla de tiempo, control de pistas y pantalla completa (botón, doble clic o F).
- **Espacio**: límite opcional de la carpeta y borrado automático de clips antiguos; los favoritos nunca se borran.
- **Pausa** la grabación cuando quieras y ten una lista de programas ignorados que nunca se tratan como juegos.
- **Compartir**: copia para Discord (menos de 10 MB) o enlace. El sonido del editor lo reproduce la propia app, para que se capte al compartir su ventana en pantalla.
- **Idiomas**: English, Español, Français, Deutsch y Русский. Por defecto usa el idioma del sistema; se cambia en Ajustes → General.
- **Iniciar con Windows**, normal o minimizado en la bandeja (Ajustes → General).
- Avisos con sonido y notificación, tema claro/oscuro, colores y luz de grabación personalizables.

## Actualizar
La app avisa sola al abrirla cuando hay versión nueva (Ajustes → **Buscar actualizaciones**). Si algo se queda a medias, el `actualizar.log` junto al exe dice qué pasó.

## Si algo falla
Ajustes → Guardado y enlaces → **Crear informe**. Genera `informe-rustclip.txt` (sin rutas personales) para adjuntarlo en un [issue](../../issues). Los errores también se guardan en `rustclip.log`.

## Compilar
Rust estable. En Windows: `cargo build --release`. Desde Linux: target `x86_64-pc-windows-gnu` con mingw-w64. `WebView2Loader.dll` (del crate `webview2-com-sys`) va junto al exe. El instalador se genera con NSIS: `makensis installer/rustclip.nsi`.

Las traducciones están en `src/lang.tsv` (español · inglés · francés · alemán · ruso, una línea cada una); se agradecen correcciones por pull request.

Detalles técnicos: captura con Windows Graphics Capture (`gfxcapture` de FFmpeg), audio por WASAPI (loopback por proceso para grabar, reproducción en modo compartido en el editor), interfaz en WebView2 servida por un servidor local con token.

## Paquete de pip
En `pip/` está el paquete `rustclip` de PyPI (solo descarga el instalador del último release, no hay que republicarlo con cada versión). Para publicarlo: `cd pip && python -m build && twine upload dist/*`.

## Publicar una versión nueva (para quien mantiene el proyecto)
1. Sube el número de `version` en `Cargo.toml` (por ejemplo `1.0.2`) y compila.
2. Crea el instalador: `makensis -DVERSION=1.0.2 installer/rustclip.nsi`.
3. Crea el zip portable (`rustclip.exe`, `WebView2Loader.dll`, `instalar-ffmpeg.bat`, `README.md`, `LICENSE` dentro de una carpeta `RustClip`). **Su nombre debe terminar en `-portable.zip`**: es el archivo que descarga el actualizador automático.
4. En GitHub → Releases crea el tag `v1.0.2` (el mismo número) y sube ambos archivos. Quien tenga una versión anterior verá el aviso al abrir la app.

## Licencia
MIT — ver [LICENSE](LICENSE).
