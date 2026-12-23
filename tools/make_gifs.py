"""Records the animated GIFs of the user guide (docs/manual/img/*.gif) from the
real app, so they can be made again whenever the interface changes.

    cargo build -p app
    python tools/make_gifs.py [clip ...]

Needs Python 3 with Pillow. Each clip opens a worksheet in the app's recording
mode (VNOMEN_GIF, see app/src/shot.rs), types its key script one step at a
time, saves a frame after every step, and the frames become one GIF.
"""
import os, re, shutil, subprocess, sys, tempfile
from PIL import Image, ImageChops
import hidden

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# the app to record: VNOMEN_EXE, or the debug build
EXE = os.environ.get("VNOMEN_EXE") or os.path.join(ROOT, "target", "debug", "vnomen.exe" if os.name == "nt" else "vnomen")
OUT = os.path.join(ROOT, "docs", "manual", "img")
EMPTY = '{"app":"vNomen","file_version":1,"regions":[],"format":{"decimals":3,"sci_above":1e12,"sci_below":0.0001}}'

# name: (worksheet or None for an empty one, page zoom, key script, crop box in window pixels)
CLIPS = {
    "first-calculation": (None, 1.4,
        "{new:30,30}F=12 kN{enter}{enter}L=5 m{enter}{enter}M=F*L/4{enter}{enter}M={wait}kN*m{esc}{wait}",
        (40, 190, 1000, 900)),
    "typing-math": (None, 1.4,
        "{new:30,30}d=20 mm{enter}{enter}A_s=\\pi*d^2{right}/4{right}=mm^2{esc}{wait}"
        "{new:30,190}r=sqrt(A_s/\\pi{right}{right}=mm{esc}{wait}",
        (40, 190, 1000, 900)),
    "functions-matrices": (None, 1.4,
        "{new:30,30}f(x)=x^2{right}-3*x{enter}{enter}f(5)={enter}{enter}K_e=[1,2;3,4{right}{enter}{enter}K_e^-1{right}={esc}{wait}",
        (40, 190, 1000, 900)),
    "fsa": ("examples/beam.vnomen", 1.2, "{wait}{wait}{!fsa}{wait}{wait}{wait}{!fsa}{wait}", (40, 190, 1100, 1000)),
    "plot": (None, 1.3, "{new:30,30}f(x)=sin(x)*x{wait}{!plot}{wait}{wait}{esc}{wait}", (40, 190, 1100, 1000)),
    "surface": (None, 1.3, "{new:30,30}w(x,y)=sin(x)*cos(y){wait}{!surface}{wait}{wait}{esc}{wait}"
        "{press:450,420}{move:480,425}{move:510,430}{move:540,435}{move:570,440}{move:600,445}{move:630,450}{release:630,450}{wait}{esc}{wait}{click:360,360}{esc}{wait}{click:573,18}{click:158,60}{wait}{wait}", (40, 190, 1100, 1000)),
    "text": (None, 1.4, "{new:30,30}\"Beam design: loads{esc}{wait}{new:30,90}q=8 kN/m{esc}{wait}", (40, 190, 1000, 600)),
    "search": ("examples/rc_beam_smf.vnomen", 1.0, "{wait}{ctrl+f}{wait}η{wait}{enter}{wait}{enter}{wait}{esc}{wait}", (0, 180, 1800, 1180)),
}

def steps(keys):
    """The steps of a script, as the app splits them: a character or a {…} token."""
    return re.findall(r"\{[^}]*\}|.", keys)

def duration(step):
    if step in ("{enter}", "{esc}"): return 500
    if step == "{wait}": return 700
    if step.startswith("{!") or step.startswith("{new"): return 900
    if step.startswith("{"): return 250
    return 110

def record(name, sheet, zoom, keys, box, width=720):
    tmp = tempfile.mkdtemp(prefix="vnomen-gif-")
    try:
        if sheet is None:
            sheet = os.path.join(tmp, "empty.vnomen")
            open(sheet, "w").write(EMPTY)
        else:
            sheet = os.path.join(ROOT, sheet)
        frames_dir = os.path.join(tmp, "frames")
        os.makedirs(frames_dir)
        env = dict(os.environ, VNOMEN_OPEN=sheet, VNOMEN_GIF=frames_dir, VNOMEN_KEYS=keys, VNOMEN_CANVAS_ZOOM=str(zoom))
        subprocess.run([EXE], env=env, check=True, timeout=240, capture_output=True)
        files = sorted(f for f in os.listdir(frames_dir) if f.endswith(".png"))
        times = [900] + [duration(s) for s in steps(keys)]
        frames, durs = [], []
        for f, t in zip(files, times):
            im = Image.open(os.path.join(frames_dir, f)).convert("RGB").crop(box)
            im = im.resize((width, round(im.height * width / im.width)), Image.LANCZOS)
            if frames and not ImageChops.difference(im, frames[-1]).getbbox():
                durs[-1] += t          # same picture: show the last one longer
                continue
            frames.append(im)
            durs.append(t)
        durs[-1] += 2500               # hold the result before it starts again
        pal = [f.quantize(colors=128, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE) for f in frames]
        out = os.path.join(OUT, name + ".gif")
        pal[0].save(out, save_all=True, append_images=pal[1:], duration=durs, loop=0, optimize=True, disposal=1)
        print(f"{name}.gif: {len(frames)} frames, {os.path.getsize(out) // 1024} KB")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

if __name__ == "__main__":
    hidden.rerun()
    os.makedirs(OUT, exist_ok=True)
    for name in sys.argv[1:] or CLIPS:
        record(name, *CLIPS[name])
