#!/usr/bin/env python3
"""Draw every picture that carries the SolverOMSI logo from the master files in assets/logos.

    python scripts/make-icons.py

Needs Chrome or Chromium (CHROME=<path>) and ffmpeg; nothing else, on any system.

    solveromsi.svg          the logo: hazard-stripe frame, sign and name (64 px and larger)
    solveromsi-small.svg    the frame and the sign, no name (32 to 48 px)
    solveromsi-mini.svg     the sign in a plain yellow frame (16 to 24 px)
    solveromsi-square.svg   the logo without rounded corners (systems that cut their own)
    solveromsi-mark.svg     the sign and the name alone
    solver-sign.svg         the sign alone
    solveromsi-wordmark-*   the name in one line, for dark (light) and light (dark) surfaces

The files keep openOMSI's names (openomsi.ico, ...), which the build scripts look for.
"""
import base64, json, math, os, pathlib, re, shutil, struct, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

ROOT = pathlib.Path(__file__).resolve().parent.parent
LOGOS, APP, LOADING, UI = ROOT / "assets/logos", ROOT / "assets/icons/app", ROOT / "assets/loading", ROOT / "launcher/ui"
YELLOW, INK = "#ffcc00", "#121214"
TMP = pathlib.Path(tempfile.mkdtemp(prefix="solver-art-"))


def chrome():
    for c in (os.environ.get("CHROME"), shutil.which("google-chrome"), shutil.which("chromium"), shutil.which("chrome"),
              r"C:\Program Files\Google\Chrome\Application\chrome.exe",
              "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"):
        if c and pathlib.Path(c).exists():
            return c
    sys.exit("Chrome was not found: set CHROME to its program")


CHROME = chrome()
logo = {n: (LOGOS / f"{n}.svg").read_text("utf8") for n in (
    "solveromsi", "solveromsi-small", "solveromsi-mini", "solveromsi-square", "solveromsi-mark", "solver-sign", "solveromsi-wordmark-light")}
body = lambda n: re.sub(r"^<svg[^>]*><title>[^<]*</title>|</svg>\s*$", "", logo[n])


def svg(w, h, inner, box=None):
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{box or f"0 0 {w} {h}"}">{inner}</svg>\n'


def shot(name, picture, w, h, out, extra=()):
    """`picture` (SVG) as a picture file of exactly `w` x `h` pixels."""
    page, raw = TMP / f"{name}.html", TMP / f"{name}.png"
    page.write_text(f'<!doctype html><meta charset="utf-8"><style>html,body{{margin:0;background:transparent}}svg{{display:block}}</style>{picture}', "utf8")
    subprocess.run([CHROME, "--headless=new", "--disable-gpu", "--hide-scrollbars", "--force-device-scale-factor=1", "--default-background-color=00000000",
                    f"--user-data-dir={TMP / ('profile-' + name)}", f"--window-size={max(w, 600)},{max(h, 400)}", "--virtual-time-budget=2000",
                    f"--screenshot={raw}", page.as_uri()], check=True, capture_output=True, timeout=60)
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", str(raw), "-vf", f"crop={w}:{h}:0:0", *extra, str(out)], check=True)


def tile(px):
    """The logo at `px` pixels: the drawing that is readable at that size."""
    if px <= 24:  # a frame of whole pixels, so that its edge is sharp
        b = max(2, round(px / 8)) * 1024 / px
        parts = re.findall(r"<path[^>]*/>", body("solveromsi-mini"))
        return svg(px, px, parts[0] + f'<rect x="{b}" y="{b}" width="{1024 - 2 * b}" height="{1024 - 2 * b}" rx="96" fill="{INK}"/>' + parts[2], "0 0 1024 1024")
    return svg(px, px, body("solveromsi-small" if px <= 48 else "solveromsi"), "0 0 1024 1024")


def ico(sizes, out):
    head, data, off = b"", b"", 6 + 16 * len(sizes)
    for s in sizes:
        f = TMP / f"tile-{s}.out.png"
        if s == 256:
            b = f.read_bytes()
        else:
            raw = subprocess.run(["ffmpeg", "-v", "error", "-i", str(f), "-f", "rawvideo", "-pix_fmt", "bgra", "-"], check=True, capture_output=True).stdout
            assert len(raw) == s * s * 4
            b = struct.pack("<IiiHHIIiiII", 40, s, 2 * s, 1, 32, 0, 0, 0, 0, 0, 0)
            b += b"".join(raw[y * s * 4:(y + 1) * s * 4] for y in range(s - 1, -1, -1)) + b"\0" * (((s + 31) // 32) * 4 * s)
        head += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(b), off + len(data))
        data += b
    out.write_bytes(struct.pack("<HHH", 0, 1, len(sizes)) + head + data)


def icns(out):
    kinds = {"ic11": 32, "ic12": 64, "ic07": 128, "ic13": 256, "ic08": 256, "ic14": 512, "ic09": 512, "ic10": 1024}
    data = b"".join(k.encode() + struct.pack(">I", 8 + len(b)) + b for k, b in ((k, (TMP / f"mac-{n}.out.png").read_bytes()) for k, n in kinds.items()))
    out.write_bytes(b"icns" + struct.pack(">I", 8 + len(data)) + data)


def spinner():
    """The loading screen's animation: the sign turns a third of a circle (then it looks as at
    the start) and rests. The frames and their times are those of mark-frames.json."""
    frames = json.loads((LOADING / "mark-frames.json").read_text("utf8"))
    last, inner = len(frames) - 1, ""
    for i, f in enumerate(frames):
        t = i / last
        turn = 120 * (t * t * t * (t * (6 * t - 15) + 10))
        inner += f'<svg x="{f["x"]}" y="{f["y"]}" width="{f["width"]}" height="{f["height"]}" viewBox="0 0 1024 1024"><g transform="rotate({turn:.3f} 512 512)">{body("solver-sign")}</g></svg>'
    return svg(1024, 1024, inner)


def stripes(x, y, w, h, step=None):
    """A strip of hazard stripes (45 degrees), cut to its ends."""
    step = step or 2 * h
    marks = "".join(f"M{x + k * step - h} {y + h}l{h} {-h}h{step / 2}l{-h} {h}z" for k in range(0, math.ceil((w + 2 * h) / step) + 1))
    key = f"c{x}-{y}".replace(".", "_")
    return f'<clipPath id="{key}"><rect x="{x}" y="{y}" width="{w}" height="{h}"/></clipPath><g clip-path="url(#{key})"><rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{INK}"/><path d="{marks}" fill="{YELLOW}"/></g>'


wordmark_h = float(re.search(r'viewBox="0 0 1200 ([\d.]+)"', logo["solveromsi-wordmark-light"])[1])
hero_h = wordmark_h + 26 + 20
hero = body("solveromsi-wordmark-light") + stripes(0, wordmark_h + 26, 1200, 20)
mac = svg(1024, 1024, f'<g transform="translate(100 100) scale({824 / 1024})">{body("solveromsi")}</g>')
android = f'<g transform="translate(512 512) scale(.68) translate(-562 -510)">{body("solveromsi-mark")}</g>'
sidebar = svg(164, 314, f'<rect width="164" height="314" fill="{INK}"/>{stripes(0, 0, 164, 10)}<svg x="26" y="48" width="112" height="112" viewBox="0 0 1024 1024">{body("solveromsi")}</svg>')
header = svg(150, 57, f'<rect width="150" height="57" fill="{INK}"/><svg x="99" y="8" width="41" height="41" viewBox="0 0 1024 1024">{body("solveromsi-small")}</svg>')
(APP / "openomsi.svg").write_text(logo["solveromsi"], "utf8", newline="\n")
(APP / "openomsi-ios.svg").write_text(logo["solveromsi-square"], "utf8", newline="\n")
(APP / "openomsi-macos.svg").write_text(mac, "utf8", newline="\n")
(APP / "installer-sidebar.svg").write_text(sidebar, "utf8", newline="\n")
(APP / "installer-header.svg").write_text(header, "utf8", newline="\n")
(UI / "logo.svg").write_text(logo["solveromsi-small"], "utf8", newline="\n")
for shade in ("light", "dark"):
    shutil.copyfile(LOGOS / f"solveromsi-wordmark-{shade}.svg", UI / ("wordmark.svg" if shade == "light" else "wordmark-dark.svg"))

inter = base64.b64encode((UI / "fonts/InterVariable.woff2").read_bytes()).decode()
face = f'<style>@font-face{{font-family:"Inter Variable";src:url(data:font/woff2;base64,{inter})}}</style>'
dmg = (APP / "dmg-background.svg").read_text("utf8")
box = lambda px: "0 0 1024 1024"
jobs = [(f"tile-{n}", tile(n), n, n, TMP / f"tile-{n}.out.png", ()) for n in (16, 20, 24, 32, 48, 64, 128, 256, 512)]
jobs += [(f"mac-{n}", mac.replace('width="1024" height="1024"', f'width="{n}" height="{n}"', 1), n, n, TMP / f"mac-{n}.out.png", ()) for n in (32, 64, 128, 256, 512, 1024)]
jobs += [("app-logo", svg(360, 360, body("solveromsi"), "0 0 1024 1024"), 360, 360, UI / "app-logo.png", ()),
         ("discord", svg(1024, 1024, body("solveromsi-square"), "0 0 1024 1024"), 1024, 1024, APP / "solveromsi.png", ()),  # its name is its key in the Discord application
         ("spinner", spinner(), 1024, 1024, LOADING / "mark.png", ()),
         ("hero", svg(2400, round(2 * hero_h), hero, f"0 0 1200 {hero_h}"), 2400, round(2 * hero_h), LOADING / "wordmark.png", ()),
         ("sidebar", svg(328, 628, re.sub(r"^<svg[^>]*>|</svg>\s*$", "", sidebar), "0 0 164 314"), 328, 628, APP / "installer-sidebar.bmp", ("-pix_fmt", "bgr24")),
         ("header", svg(300, 114, re.sub(r"^<svg[^>]*>|</svg>\s*$", "", header), "0 0 150 57"), 300, 114, APP / "installer-header.bmp", ("-pix_fmt", "bgr24"))]
jobs += [(f"dmg-{k}", face + dmg.replace('width="540" height="400"', f'width="{540 * k}" height="{400 * k}"', 1), 540 * k, 400 * k, APP / f"dmg-background{'' if k == 1 else '@2x'}.png", ()) for k in (1, 2)]
jobs += [(f"apple-{k}", svg(120 * k, 120 * k, body("solveromsi"), "0 0 1024 1024"), 120 * k, 120 * k, ROOT / f"apple/Resources/Assets.xcassets/AppLogo.imageset/app-logo@{k}x.png", ()) for k in (2, 3)]
jobs += [(f"android-{d}", svg(n, n, android, "0 0 1024 1024"), n, n, ROOT / f"android/res/mipmap-{d}/ic_launcher_foreground.png", ()) for d, n in (("mdpi", 108), ("hdpi", 162), ("xhdpi", 216), ("xxhdpi", 324), ("xxxhdpi", 432))]
with ThreadPoolExecutor(6) as pool:
    list(pool.map(lambda j: shot(*j[:5], extra=j[5]), jobs))
for n in (256, 512):
    shutil.copyfile(TMP / f"tile-{n}.out.png", APP / f"openomsi-{n}.png")
ico((16, 20, 24, 32, 48, 64, 128, 256), APP / "openomsi.ico")
icns(APP / "openomsi.icns")
shutil.rmtree(TMP, ignore_errors=True)
print(f"{len(jobs)} pictures drawn")
