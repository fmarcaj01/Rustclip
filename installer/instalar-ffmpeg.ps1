# Descarga FFmpeg (build de BtbN, con gfxcapture, NVENC y RNNoise) junto a rustclip.exe.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$d = Split-Path -Parent $MyInvocation.MyCommand.Path
$url = 'https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip'
try {
  Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile "$d\ffmpeg.zip"
  Expand-Archive "$d\ffmpeg.zip" "$d\_ff" -Force
  $f = Get-ChildItem "$d\_ff" -Recurse -Filter ffmpeg.exe | Select-Object -First 1
  Copy-Item $f.FullName "$d\ffmpeg.exe" -Force
  Write-Output 'FFmpeg instalado.'
} finally {
  Remove-Item "$d\_ff", "$d\ffmpeg.zip" -Recurse -Force -ErrorAction SilentlyContinue
}
