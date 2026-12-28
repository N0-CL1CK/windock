"""Desenha os ícones de pastas, discos e computador usados quando o usuário não tem os seus.

Desenhos próprios do projeto. Uso: python assets/icons/desenhar.py
Precisa do Microsoft Edge, que transforma cada SVG em um PNG de 256 x 256.
"""

import pathlib
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"

FOLDER = """
<defs>
  <linearGradient id="back" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#3f9fe0"/><stop offset="1" stop-color="#2b83c6"/>
  </linearGradient>
  <linearGradient id="front" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#8fd3fb"/><stop offset="1" stop-color="#52b1f0"/>
  </linearGradient>
</defs>
<path fill="url(#back)" d="M8 58 a20 20 0 0 1 20-20 h56 a20 20 0 0 1 14 6 l10 10 a12 12 0 0 0 9 4 h111
  a20 20 0 0 1 20 20 v90 h-240 z"/>
<rect x="8" y="78" width="240" height="140" rx="20" fill="url(#front)"/>
<path d="M9 99 a20 20 0 0 1 20-20 h198 a20 20 0 0 1 20 20" fill="none" stroke="#fff" stroke-opacity=".65"
  stroke-width="2"/>
<g transform="translate(128 149)" fill="none" stroke="#1f74b5" stroke-width="9" stroke-linecap="round"
  stroke-linejoin="round">%s</g>
"""

SOLID = 'fill="#1f74b5" stroke="none"'

ICONS = {
    "Pasta": FOLDER % "",
    "Downloads": FOLDER % '<circle r="42"/><path d="M0 -20 V20 M-17 4 L0 21 L17 4"/>',
    "Documentos": FOLDER
    % '<path d="M-30 -42 H10 L30 -22 V42 H-30 Z"/><path d="M-13 -8 H13 M-13 8 H13 M-13 24 H5" stroke-width="7"/>',
    "Imagens": FOLDER
    % f'<rect x="-46" y="-36" width="92" height="72" rx="10"/><circle cx="-20" cy="-12" r="8" {SOLID}/>'
    '<path d="M-40 28 L-14 6 L2 20 L20 0 L42 22"/>',
    "Músicas": FOLDER
    % f'<path d="M-16 28 V-30 L28 -40 V18"/><path d="M-16 -14 L28 -24"/><ellipse cx="-28" cy="29" rx="14" ry="11" {SOLID}/>'
    f'<ellipse cx="16" cy="19" rx="14" ry="11" {SOLID}/>',
    "Vídeos": FOLDER
    % f'<rect x="-46" y="-34" width="92" height="68" rx="12"/><path d="M-12 -17 L18 0 L-12 17 Z" {SOLID}/>',
    "Área de Trabalho": FOLDER
    % f'<rect x="-46" y="-36" width="92" height="72" rx="10"/><rect x="-26" y="14" width="52" height="11" rx="5.5" {SOLID}/>'
    '<path d="M-42 -20 H42" stroke-width="7"/>',
    "Objetos 3D": FOLDER
    % '<path d="M0 -44 L38 -22 V22 L0 44 L-38 22 V-22 Z"/><path d="M-38 -22 L0 0 L38 -22 M0 0 V44"/>',
    "Disco": """
<defs>
  <linearGradient id="top" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#f4f5f7"/><stop offset="1" stop-color="#c3c7cd"/>
  </linearGradient>
  <linearGradient id="face" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#a9aeb6"/><stop offset="1" stop-color="#7d828b"/>
  </linearGradient>
</defs>
<path fill="url(#face)" d="M8 158 H248 V192 a18 18 0 0 1 -18 18 H26 a18 18 0 0 1 -18 -18 Z"/>
<path fill="url(#top)" d="M56 46 H200 a18 18 0 0 1 17 12 L248 156 a8 8 0 0 1 -8 10 H16 a8 8 0 0 1 -8 -10 L39 58
  a18 18 0 0 1 17 -12 Z"/>
<path d="M56 47 H200 a18 18 0 0 1 16 11" fill="none" stroke="#fff" stroke-width="2"/>
<circle cx="218" cy="188" r="7" fill="#4cd964"/>
<path d="M32 188 H120" stroke="#5f646c" stroke-width="7" stroke-linecap="round"/>
""",
    "Este Computador": """
<defs>
  <linearGradient id="screen" x1="0" y1="0" x2="1" y2="1">
    <stop offset="0" stop-color="#6fd0ff"/><stop offset=".55" stop-color="#3f7df0"/><stop offset="1" stop-color="#7b4fe0"/>
  </linearGradient>
  <linearGradient id="metal" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#e9ebee"/><stop offset="1" stop-color="#b4b9c0"/>
  </linearGradient>
</defs>
<path d="M104 178 H152 L160 222 H96 Z" fill="#9ba0a8"/>
<rect x="74" y="216" width="108" height="12" rx="6" fill="url(#metal)"/>
<rect x="8" y="28" width="240" height="158" rx="18" fill="url(#metal)"/>
<rect x="18" y="38" width="220" height="138" rx="10" fill="#15171c"/>
<rect x="24" y="44" width="208" height="126" rx="6" fill="url(#screen)"/>
""",
}

PAGE = (
    '<!doctype html><style>html,body{margin:0;background:transparent;overflow:hidden}svg{display:block}</style>'
    '<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">%s</svg>'
)


def draw(name, svg, folder):
    page = folder / f"{name}.html"
    page.write_text(PAGE % svg, encoding="utf-8")
    command = [EDGE, "--headless=new", "--disable-gpu", "--no-first-run", "--hide-scrollbars"]
    command += [f"--user-data-dir={folder / ('perfil ' + name)}", "--default-background-color=00000000"]
    command += ["--force-device-scale-factor=1", "--window-size=256,256"]
    return subprocess.Popen(
        command + [f"--screenshot={HERE / (name + '.png')}", page.as_uri()],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def main():
    chosen = sys.argv[1:] or list(ICONS)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        for start in range(0, len(chosen), 3):
            running = [draw(name, ICONS[name], pathlib.Path(folder)) for name in chosen[start : start + 3]]
            for process in running:
                process.wait(timeout=60)


if __name__ == "__main__":
    main()
