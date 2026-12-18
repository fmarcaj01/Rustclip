# Lo lanza RustClip al actualizar: espera a que se cierre, copia la versión nueva encima y la vuelve a abrir.
param([string]$Dir)
$ErrorActionPreference = 'SilentlyContinue'
$t = Get-Date
# Si se estaba guardando una sesión larga, se espera (hasta 15 min) a que termine.
while ((Get-Process rustclip -ErrorAction SilentlyContinue) -and (((Get-Date) - $t).TotalSeconds -lt 900)) { Start-Sleep -Milliseconds 500 }
Get-Process rustclip -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 1
$exe = Get-ChildItem "$Dir\update_tmp" -Recurse -Filter rustclip.exe | Select-Object -First 1
if ($exe) {
  $from = $exe.DirectoryName
  for ($i = 0; $i -lt 30; $i++) {
    try {
      Copy-Item "$from\rustclip.exe" "$Dir\rustclip.exe" -Force -ErrorAction Stop
      if (Test-Path "$from\WebView2Loader.dll") { Copy-Item "$from\WebView2Loader.dll" "$Dir\WebView2Loader.dll" -Force -ErrorAction Stop }
      break
    } catch { Start-Sleep -Seconds 1 }
  }
}
Remove-Item "$Dir\update_tmp", "$Dir\actualizacion.zip" -Recurse -Force
Start-Process "$Dir\rustclip.exe"
