; Instalador de RustClip (NSIS). Se instala para el usuario actual, sin permisos de administrador.
Unicode true
!define NAME "RustClip"
!ifndef VERSION
  !define VERSION "1.0.0"
!endif
!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\RustClip"

Name "${NAME} ${VERSION}"
OutFile "RustClip-Setup-${VERSION}.exe"
InstallDir "$LOCALAPPDATA\Programs\RustClip"
RequestExecutionLevel user
SetCompressor /SOLID lzma
Icon "..\icon.ico"
UninstallIcon "..\icon.ico"

!include "MUI2.nsh"
!define MUI_ICON "..\icon.ico"
!define MUI_UNICON "..\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\rustclip.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir RustClip"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Spanish"

Section "RustClip" SecMain
  SectionIn RO
  nsExec::Exec 'taskkill /F /IM rustclip.exe'
  Sleep 500
  SetOutPath "$INSTDIR"
  File "..\target\x86_64-pc-windows-gnu\release\rustclip.exe"
  File "WebView2Loader.dll"
  File "..\LEEME.md"
  WriteUninstaller "$INSTDIR\Desinstalar.exe"
  CreateDirectory "$SMPROGRAMS\RustClip"
  CreateShortcut "$SMPROGRAMS\RustClip\RustClip.lnk" "$INSTDIR\rustclip.exe"
  CreateShortcut "$SMPROGRAMS\RustClip\Desinstalar RustClip.lnk" "$INSTDIR\Desinstalar.exe"
  WriteRegStr HKCU "${UNINST}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$INSTDIR\rustclip.exe"
  WriteRegStr HKCU "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
SectionEnd

Section "Descargar FFmpeg (necesario, unos 200 MB)" SecFfmpeg
  DetailPrint "Descargando FFmpeg..."
  SetOutPath "$INSTDIR"
  File "instalar-ffmpeg.ps1"
  nsExec::ExecToLog 'powershell -NoProfile -ExecutionPolicy Bypass -File "$INSTDIR\instalar-ffmpeg.ps1"'
  Pop $0
  IfFileExists "$INSTDIR\ffmpeg.exe" +2 0
    MessageBox MB_ICONEXCLAMATION "No se pudo descargar FFmpeg. Comprueba tu conexión y ejecuta de nuevo el instalador, o copia ffmpeg.exe a:$\n$INSTDIR"
SectionEnd

Section "Acceso directo en el escritorio" SecDesktop
  CreateShortcut "$DESKTOP\RustClip.lnk" "$INSTDIR\rustclip.exe"
SectionEnd

Section /o "Iniciar con Windows (en la bandeja)" SecStartup
  CreateShortcut "$SMSTARTUP\RustClip.lnk" "$INSTDIR\rustclip.exe" "--minimizado"
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /F /IM rustclip.exe'
  Sleep 500
  Delete "$INSTDIR\rustclip.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\ffmpeg.exe"
  Delete "$INSTDIR\LEEME.md"
  Delete "$INSTDIR\instalar-ffmpeg.ps1"
  Delete "$INSTDIR\rustclip.log"
  Delete "$INSTDIR\rustclip.old.log"
  Delete "$INSTDIR\ffmpeg.log"
  Delete "$INSTDIR\estado.json"
  Delete "$INSTDIR\informe-rustclip.txt"
  RMDir /r "$INSTDIR\buffer"
  RMDir /r "$INSTDIR\portadas"
  RMDir /r "$INSTDIR\update_tmp"
  Delete "$INSTDIR\actualizar.log"
  Delete "$INSTDIR\actualizar.ps1"
  Delete "$INSTDIR\actualizacion.zip"
  Delete "$INSTDIR\comando.txt"
  Delete "$INSTDIR\Desinstalar.exe"
  ; config.toml y tus clips se conservan.
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\RustClip\*.lnk"
  RMDir "$SMPROGRAMS\RustClip"
  Delete "$DESKTOP\RustClip.lnk"
  Delete "$SMSTARTUP\RustClip.lnk"
  ; «Iniciar con Windows» y «Ejecutar como administrador» (se activan desde Ajustes).
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "RustClip"
  DeleteRegValue HKCU "Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers" "$INSTDIR\rustclip.exe"
  DeleteRegKey HKCU "${UNINST}"
SectionEnd
