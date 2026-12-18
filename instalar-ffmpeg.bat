@echo off
cd /d "%~dp0"
if exist ffmpeg.exe (echo FFmpeg ya esta instalado. & pause & exit /b)
echo Descargando FFmpeg (unos 200 MB)...
curl -L -f -o ffmpeg.zip https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip || (echo Fallo la descarga & pause & exit /b 1)
mkdir _ff & tar -xf ffmpeg.zip -C _ff
for /r _ff %%f in (ffmpeg.exe) do if exist "%%f" copy "%%f" . >nul
rmdir /s /q _ff & del ffmpeg.zip
if exist ffmpeg.exe (echo Listo. Ya puedes abrir rustclip.exe) else (echo Algo ha fallado)
pause
