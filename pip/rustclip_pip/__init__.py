"""Descarga y lanza el instalador de RustClip desde GitHub (solo stdlib)."""
import json, os, subprocess, sys, tempfile, urllib.request

REPO = "fmarcaj01/Rustclip"


def _solo_windows():
    if os.name != "nt":
        sys.exit("RustClip solo funciona en Windows.")


def instalar():
    _solo_windows()
    req = urllib.request.Request(f"https://api.github.com/repos/{REPO}/releases/latest", headers={"User-Agent": "rustclip-pip"})
    with urllib.request.urlopen(req, timeout=30) as r:
        rel = json.load(r)
    url = next((a["browser_download_url"] for a in rel.get("assets", []) if a["name"].lower().endswith(".exe") and "setup" in a["name"].lower()), None)
    if not url or not url.lower().startswith(f"https://github.com/{REPO.lower()}/releases/download/"):
        sys.exit("No encuentro el instalador en el último release.")
    dest = os.path.join(tempfile.mkdtemp(prefix="rustclip-"), os.path.basename(url))
    print(f"Descargando {rel.get('tag_name', '')}...")
    urllib.request.urlretrieve(url, dest)
    print("Abriendo el instalador...")
    subprocess.run([dest], check=False)


def abrir():
    _solo_windows()
    exe = os.path.join(os.environ.get("LOCALAPPDATA", ""), "Programs", "RustClip", "rustclip.exe")
    if not os.path.exists(exe):
        sys.exit("RustClip no está instalado. Ejecuta: rustclip-install")
    subprocess.Popen([exe], cwd=os.path.dirname(exe))
