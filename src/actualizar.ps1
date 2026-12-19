# Lo lanza RustClip al actualizar: espera a que se cierre, copia la versión nueva encima y la vuelve a abrir.
param([string]$Dir)
$ErrorActionPreference = 'Continue'
$log = Join-Path $Dir 'actualizar.log'
function L($m) { try { Add-Content -LiteralPath $log -Value ("{0} {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) } catch {} }
Set-Content -LiteralPath $log -Value '' -ErrorAction SilentlyContinue
L "inicio, carpeta $Dir"
try {
  $t = Get-Date
  # Si se estaba guardando una sesión larga, se espera (hasta 2 min) a que termine.
  while ((Get-Process rustclip -ErrorAction SilentlyContinue) -and (((Get-Date) - $t).TotalSeconds -lt 120)) { Start-Sleep -Milliseconds 500 }
  Get-Process rustclip -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Seconds 2
  L 'rustclip cerrado'
  $exe = Get-ChildItem -LiteralPath (Join-Path $Dir 'update_tmp') -Recurse -Filter rustclip.exe | Select-Object -First 1
  if ($exe) {
    $from = $exe.DirectoryName
    $copied = $false
    for ($i = 0; $i -lt 30 -and -not $copied; $i++) {
      try {
        Copy-Item -LiteralPath (Join-Path $from 'rustclip.exe') -Destination (Join-Path $Dir 'rustclip.exe') -Force -ErrorAction Stop
        $dll = Join-Path $from 'WebView2Loader.dll'
        if (Test-Path -LiteralPath $dll) { Copy-Item -LiteralPath $dll -Destination (Join-Path $Dir 'WebView2Loader.dll') -Force -ErrorAction Stop }
        $copied = $true
      } catch { L "copia fallida: $($_.Exception.Message)"; Start-Sleep -Seconds 1 }
    }
    L "copiado: $copied"
  } else { L 'no hay exe nuevo' }
  Remove-Item -LiteralPath (Join-Path $Dir 'update_tmp'), (Join-Path $Dir 'actualizacion.zip') -Recurse -Force -ErrorAction SilentlyContinue
} catch { L "error: $($_.Exception.Message)" }
try {
  Start-Process -FilePath (Join-Path $Dir 'rustclip.exe') -WorkingDirectory $Dir
  L 'abierto'
} catch { L "no se pudo abrir: $($_.Exception.Message)" }
