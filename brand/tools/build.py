#!/usr/bin/env python3
"""Bunker brand build: SVG sources -> Android VectorDrawables + preview.html.

    python3 brand/tools/build.py            # write drawables and preview.html
    python3 brand/tools/build.py --check    # also render each drawable back
                                            # to SVG and diff it against its
                                            # source (needs rsvg-convert, magick)

The SVG sources in brand/svg/ are the originals; the drawables are generated.
The converter accepts only what the sources use: <svg viewBox>, <g> with
"translate(x,y)" and/or "scale(s)" (applied scale-first, the same order a
VectorDrawable <group> uses), and <path> with fill, fill-rule, stroke,
stroke-width, stroke-linecap and stroke-linejoin. Anything else is an error.
"""
import os
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
BRAND = os.path.dirname(HERE)
REPO = os.path.dirname(BRAND)
RES = os.path.join(REPO, "android", "src", "main", "res", "drawable")
SVG_NS = "{http://www.w3.org/2000/svg}"

# source -> drawable name
OUTPUTS = {
    "launcher_foreground.svg": "ic_launcher_foreground",
    "launcher_background.svg": "ic_launcher_background",
    "launcher_monochrome.svg": "ic_launcher_monochrome",
    "mark.svg": "bunker_mark",
    "wordmark.svg": "bunker_wordmark",
    "lockup.svg": "bunker_lockup",
    "splash_icon.svg": "bunker_splash_icon",
    "ic_sealed.svg": "bunker_ic_sealed",
    "ic_exposed.svg": "bunker_ic_exposed",
    "header_sealed.svg": "bunker_header_sealed",
    "header_exposed.svg": "bunker_header_exposed",
    "keys_bunkered.svg": "bunker_keys_bunkered",
    "scan.svg": "bunker_scan",
    "signed.svg": "bunker_signed",
    "wipe.svg": "bunker_wipe",
}

# Palette: hex -> (colour resource, Tokens.kt name). Mirrors values/colors.xml.
PALETTE = [
    ("#F0B90B", "bunker_yellow", "Yellow", "Primary: the mark, doors, actions"),
    ("#C99A09", "bunker_yellow_pressed", "YellowPressed", "Pressed state; the open door leaf"),
    ("#3A3016", "bunker_yellow_muted", "YellowMuted", "Yellow container"),
    ("#0B0E11", "bunker_background", "Background", "Page, icon background, cut-outs"),
    ("#14181D", "bunker_surface", "Surface", "Cards, banners"),
    ("#1E2329", "bunker_surface_raised", "SurfaceRaised", "Earth mounds in illustrations"),
    ("#2B3139", "bunker_outline", "Outline", "Ground line, borders"),
    ("#FFFFFF", "bunker_white", "Text", "Wordmark, QR cards"),
    ("#9AA0A8", "bunker_text_muted", "TextMuted", "Secondary text"),
    ("#F6465D", "bunker_error", "Error", "Exposed, Wipe"),
    ("#3B1A20", "bunker_error_container", "ErrorContainer", "Warning banner fill"),
    ("#2EBD85", "bunker_ok", "Ok", "Bunkered check"),
]
COLOR_RES = {hexv.upper(): name for hexv, name, _, _ in PALETTE}

NUM = r"-?[0-9]*\.?[0-9]+(?:e-?[0-9]+)?"


def fmt(v):
    return ("%.4f" % v).rstrip("0").rstrip(".")


def parse_transform(t):
    """Returns (tx, ty, s) for 'translate(x,y)', 'scale(s)' or both in that order."""
    tx = ty = 0.0
    s = 1.0
    rest = t.strip()
    m = re.match(r"translate\(\s*(%s)[\s,]+(%s)\s*\)\s*" % (NUM, NUM), rest)
    if m:
        tx, ty = float(m.group(1)), float(m.group(2))
        rest = rest[m.end():]
    m = re.match(r"scale\(\s*(%s)\s*\)\s*" % NUM, rest)
    if m:
        s = float(m.group(1))
        rest = rest[m.end():]
    if rest:
        raise ValueError("unsupported transform: %r" % t)
    return tx, ty, s


def color(v, for_vd):
    if v is None or v == "none":
        return None
    v = v.upper()
    if not re.fullmatch(r"#[0-9A-F]{6}", v):
        raise ValueError("colour must be #RRGGBB: %r" % v)
    if for_vd:
        return "@color/" + COLOR_RES[v] if v in COLOR_RES else "#FF" + v[1:]
    return v


def svg_root(path):
    root = ET.parse(path).getroot()
    vb = [float(x) for x in root.get("viewBox").replace(",", " ").split()]
    w = float(root.get("width", vb[2]))
    h = float(root.get("height", vb[3]))
    return root, vb, w, h


def to_vector(path, name):
    root, vb, w, h = svg_root(path)
    src = os.path.relpath(path, REPO)
    out = [
        '<?xml version="1.0" encoding="utf-8"?>',
        "<!-- Generated from %s by brand/tools/build.py. Edit the SVG, not this file. -->" % src,
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"',
        '    android:width="%sdp"' % fmt(w),
        '    android:height="%sdp"' % fmt(h),
        '    android:viewportWidth="%s"' % fmt(vb[2]),
        '    android:viewportHeight="%s">' % fmt(vb[3]),
    ]

    def walk(el, depth):
        ind = "    " * depth
        for c in el:
            if not isinstance(c.tag, str):
                continue  # comment
            tag = c.tag.replace(SVG_NS, "")
            if tag == "g":
                tx, ty, s = parse_transform(c.get("transform", ""))
                attrs = []
                if s != 1:
                    attrs += ['android:scaleX="%s"' % fmt(s), 'android:scaleY="%s"' % fmt(s)]
                if tx:
                    attrs.append('android:translateX="%s"' % fmt(tx))
                if ty:
                    attrs.append('android:translateY="%s"' % fmt(ty))
                out.append(ind + "<group" + "".join("\n" + ind + "    " + a for a in attrs) + ">")
                walk(c, depth + 1)
                out.append(ind + "</group>")
            elif tag == "path":
                d = " ".join(c.get("d").split())
                attrs = []
                fill = color(c.get("fill"), True)
                if fill:
                    attrs.append('android:fillColor="%s"' % fill)
                if c.get("fill-rule") == "evenodd":
                    attrs.append('android:fillType="evenOdd"')
                stroke = color(c.get("stroke"), True)
                if stroke:
                    attrs.append('android:strokeColor="%s"' % stroke)
                    attrs.append('android:strokeWidth="%s"' % c.get("stroke-width", "1"))
                    if c.get("stroke-linecap"):
                        attrs.append('android:strokeLineCap="%s"' % c.get("stroke-linecap"))
                    if c.get("stroke-linejoin"):
                        attrs.append('android:strokeLineJoin="%s"' % c.get("stroke-linejoin"))
                attrs.append('android:pathData="%s"' % d)
                out.append(ind + "<path" + "".join("\n" + ind + "    " + a for a in attrs) + " />")
            else:
                raise ValueError("%s: unsupported element <%s>" % (path, tag))

    if vb[0] or vb[1]:
        out.append('    <group android:translateX="%s" android:translateY="%s">' % (fmt(-vb[0]), fmt(-vb[1])))
        walk(root, 2)
        out.append("    </group>")
    else:
        walk(root, 1)
    out.append("</vector>")
    return "\n".join(out) + "\n"


def vector_to_svg(xml_text):
    """Renders a VectorDrawable back to SVG, to check the conversion."""
    A = "{http://schemas.android.com/apk/res/android}"
    back = {name: hexv for hexv, name, _, _ in PALETTE}
    root = ET.fromstring(xml_text)

    def col(v):
        if v is None:
            return "none"
        if v.startswith("@color/"):
            return back[v[7:]]
        return "#" + v[3:]

    def walk(el):
        parts = []
        for c in el:
            if c.tag == "group":
                tx, ty = c.get(A + "translateX", "0"), c.get(A + "translateY", "0")
                s = c.get(A + "scaleX", "1")
                parts.append('<g transform="translate(%s,%s) scale(%s)">%s</g>' % (tx, ty, s, walk(c)))
            elif c.tag == "path":
                a = 'd="%s" fill="%s"' % (c.get(A + "pathData"), col(c.get(A + "fillColor")))
                if c.get(A + "fillType") == "evenOdd":
                    a += ' fill-rule="evenodd"'
                if c.get(A + "strokeColor"):
                    a += ' stroke="%s" stroke-width="%s" stroke-linecap="%s" stroke-linejoin="%s"' % (
                        col(c.get(A + "strokeColor")), c.get(A + "strokeWidth"),
                        c.get(A + "strokeLineCap", "butt"), c.get(A + "strokeLineJoin", "miter"))
                parts.append("<path %s/>" % a)
        return "".join(parts)

    return '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 %s %s" width="%s" height="%s">%s</svg>' % (
        root.get(A + "viewportWidth"), root.get(A + "viewportHeight"),
        root.get(A + "viewportWidth"), root.get(A + "viewportHeight"), walk(root))


def check(src, xml_text):
    with tempfile.TemporaryDirectory() as t:
        back = os.path.join(t, "back.svg")
        open(back, "w").write(vector_to_svg(xml_text))
        a, b = os.path.join(t, "a.png"), os.path.join(t, "b.png")
        _, vb, _, _ = svg_root(src)
        wpx = str(int(vb[2] * 4))
        subprocess.run(["rsvg-convert", "-w", wpx, "-b", "#808080", src, "-o", a], check=True)
        subprocess.run(["rsvg-convert", "-w", wpx, "-b", "#808080", back, "-o", b], check=True)
        r = subprocess.run(["magick", "compare", "-metric", "AE", "-fuzz", "2%", a, b, "null:"],
                           capture_output=True, text=True)
        return int(float(r.stderr.split()[0]))


# ---------------------------------------------------------------- preview --

def inline(name, **kw):
    s = open(os.path.join(BRAND, "svg", name)).read()
    s = re.sub(r"<!--.*?-->", "", s, flags=re.S)
    s = re.sub(r'\s(width|height)="[^"]*"', "", s, count=2)
    for k, v in kw.items():
        s = s.replace(k, v)
    return re.sub(r">\s+<", "><", s).strip()


def inline_concept(name):
    s = open(os.path.join(BRAND, "concepts", name)).read()
    s = re.sub(r"<!--.*?-->", "", s, flags=re.S)
    s = re.sub(r'\s(width|height)="[^"]*"', "", s, count=2)
    return re.sub(r">\s+<", "><", s).strip()


def squircle(size, n=5.0, steps=64):
    import math
    r = size / 2
    pts = []
    for i in range(steps):
        t = 2 * math.pi * i / steps
        c, s = math.cos(t), math.sin(t)
        x = r + r * (abs(c) ** (2 / n)) * (1 if c >= 0 else -1)
        y = r + r * (abs(s) ** (2 / n)) * (1 if s >= 0 else -1)
        pts.append("%s %s" % (fmt(x), fmt(y)))
    return "path('M" + " L".join(pts) + " Z')"


def adaptive(size, shape, mono=False):
    fg = inline("launcher_monochrome.svg", **{"#FFFFFF": "#D7E8CD"}) if mono else inline("launcher_foreground.svg")
    bg = '<svg viewBox="0 0 108 108"><path fill="#1F3527" d="M0,0H108V108H0Z"/></svg>' if mono \
        else inline("launcher_background.svg")
    style = "width:%dpx;height:%dpx;" % (size, size)
    if shape == "circle":
        style += "border-radius:50%;"
    elif shape == "rounded":
        style += "border-radius:%dpx;" % round(size * 0.22)
    else:
        style += "clip-path:%s;" % squircle(size)
    layer = "position:absolute;left:%spx;top:%spx;width:%spx;height:%spx" % (
        fmt(-size / 4), fmt(-size / 4), fmt(size * 1.5), fmt(size * 1.5))
    return ('<div class="ai" style="%s"><div style="%s">%s</div><div style="%s">%s</div></div>'
            % (style, layer, bg, layer, fg))


def preview():
    sizes = [48, 96, 192]
    shapes = [("circle", "Circle"), ("squircle", "Squircle"), ("rounded", "Rounded square")]

    def launcher_row(ctx, mono=False):
        cells = []
        for shape, label in shapes:
            icons = "".join('<div class="cell">%s<span>%d px</span></div>' % (adaptive(s, shape, mono), s)
                            for s in sizes)
            cells.append('<div class="shape"><h4>%s</h4><div class="row end">%s</div></div>' % (label, icons))
        return '<div class="launcher %s"><div class="ctxlabel">%s</div>%s</div>' % (
            ctx, {"light": "Light wallpaper", "dark": "Dark wallpaper", "themed": "Android 13 themed (monochrome layer)"}[ctx],
            "".join(cells))

    safe = ('<div class="safe"><svg viewBox="0 0 108 108">%s%s'
            '<rect x="18" y="18" width="72" height="72" fill="none" stroke="#9AA0A8" stroke-width=".5" stroke-dasharray="2 2"/>'
            '<circle cx="54" cy="54" r="33" fill="none" stroke="#F6465D" stroke-width=".5"/>'
            '<circle cx="54" cy="54" r="36" fill="none" stroke="#9AA0A8" stroke-width=".5" stroke-dasharray="1 2"/>'
            '</svg><p>108 dp layer. Dashed square: the 72 dp visible area. Red circle: the 66 dp safe zone. '
            'The mark is 41 &#215; 45 dp; its farthest point, a base corner, is 30.1 dp from the centre.</p></div>') % (
        re.sub(r"^<svg[^>]*>|</svg>$", "", inline("launcher_background.svg")),
        re.sub(r"^<svg[^>]*>|</svg>$", "", inline("launcher_foreground.svg")))

    concepts = [
        ("concept-a-portal.svg", "A. Portal (chosen)",
         "A concrete arch holding a round blast door on two hinges, with a slot. The arch says bunker, the round door says vault, and the slot is the QR channel. It is one colour with cut-outs, so the themed icon needs no extra artwork."),
        ("concept-b-vault-wheel.svg", "B. Vault wheel",
         "A round door with a four-spoke handwheel. Reads as a generic safe, not a bunker. The spokes clog at 48 px, and it has no slot to carry the QR story."),
        ("concept-c-pillbox.svg", "C. Pillbox",
         "A low dome with a firing slit on a slab. Strong bunker read, but at launcher size it looks like a mailbox or a helmet. The slab corners fall outside the 66 dp safe zone."),
    ]
    concept_html = "".join(
        '<figure class="concept"><div class="cbox">%s</div><div class="csmall">%s</div><figcaption><b>%s</b>%s</figcaption></figure>'
        % (inline_concept(f), inline_concept(f), t, d) for f, t, d in concepts)

    illus = [
        ("keys_bunkered.svg", "bunker_keys_bunkered", "Empty state and onboarding", "Your keys stay bunkered."),
        ("header_sealed.svg", "bunker_header_sealed", "Air-gap OK header", "Keys bunkered. Airplane mode on; Wi-Fi, Bluetooth and NFC off."),
        ("header_exposed.svg", "bunker_header_exposed", "Air-gap warning header", "Exposed: Wi-Fi is on."),
        ("scan.svg", "bunker_scan", "Scan screen", "Pass the transaction through the slot."),
        ("signed.svg", "bunker_signed", "Signed screen", "Signed. Hand it back."),
        ("wipe.svg", "bunker_wipe", "Wipe screen", "Wipe demolishes the bunker: the phrase is gone from this phone."),
    ]
    illus_html = "".join(
        '<figure class="ill">%s<figcaption><code>%s</code><b>%s</b><i>&#8220;%s&#8221;</i></figcaption></figure>'
        % (inline(f), d, w, c) for f, d, w, c in illus)

    def icon_cells(name):
        return "".join('<div class="cell"><div style="width:%dpx;height:%dpx">%s</div><span>%d px</span></div>'
                       % (s, s, inline(name), s) for s in (24, 48, 72))

    banners = (
        '<div class="banner ok"><div class="bi">%s</div><div><b class="okc">Keys bunkered</b>'
        '<span>Bunker sealed &#8212; airplane mode on; Wi-Fi, Bluetooth and NFC off.</span></div></div>'
        '<div class="banner bad"><div class="bi">%s</div><div><b class="errc">Exposed: Wi-Fi is on</b>'
        '<span>Turn on airplane mode and switch off every radio before using a seed.</span></div></div>'
    ) % (inline("ic_sealed.svg"), inline("ic_exposed.svg"))

    swatches = "".join(
        '<div class="sw"><div class="chip" style="background:%s"></div><b>%s</b><code>%s</code><code>Tokens.%s</code><span>%s</span></div>'
        % (h, h, n, t, u) for h, n, t, u in PALETTE)

    splash = ('<div class="splash"><div class="phone"><div class="circle">%s</div></div>'
              '<p>240 dp icon inside the SplashScreen circle mask, on <code>bunker_background</code>. '
              'The mark stays in the central 160 dp, so it also fits the 288/192 dp spec for icons without a background.</p></div>'
              % inline("splash_icon.svg"))

    lockup_on_yellow = inline("lockup.svg", **{"#F0B90B": "#0B0E11", "#FFFFFF": "#0B0E11"})

    html = TEMPLATE.format(
        light=launcher_row("light"), dark=launcher_row("dark"), themed=launcher_row("themed", True),
        safe=safe, concepts=concept_html,
        wordmark=inline("wordmark.svg"), lockup=inline("lockup.svg"), lockup_y=lockup_on_yellow,
        mark=inline("mark.svg"),
        illus=illus_html, sealed=icon_cells("ic_sealed.svg"), exposed=icon_cells("ic_exposed.svg"),
        banners=banners, splash=splash, swatches=swatches)
    open(os.path.join(BRAND, "preview.html"), "w").write(html)


TEMPLATE = """<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Bunker brand sheet</title>
<!-- Generated by brand/tools/build.py from brand/svg and brand/concepts. -->
<style>
:root{{--bg:#0B0E11;--surface:#14181D;--raised:#1E2329;--outline:#2B3139;--text:#FFFFFF;--muted:#9AA0A8;--y:#F0B90B;--err:#F6465D;--errc:#3B1A20;--ok:#2EBD85}}
*{{box-sizing:border-box}}
body{{margin:0;background:var(--bg);color:var(--text);font:15px/1.45 -apple-system,"Segoe UI",Roboto,"Noto Sans","DejaVu Sans",Helvetica,Arial,sans-serif}}
main{{max-width:1240px;margin:0 auto;padding:32px 16px 48px}}
h1{{margin:0 0 4px;font-size:28px}} h2{{margin:40px 0 12px;font-size:13px;letter-spacing:.12em;text-transform:uppercase;color:var(--y)}}
h4{{margin:0 0 8px;font-weight:500;color:var(--muted);font-size:13px}}
p{{color:var(--muted);margin:6px 0}} code{{font:12px ui-monospace,monospace;color:var(--muted)}}
.row{{display:flex;flex-wrap:wrap;gap:20px}} .end{{align-items:flex-end}}
.launcher{{border-radius:16px;padding:16px 20px 20px;margin-bottom:14px;display:flex;flex-wrap:wrap;gap:28px;position:relative;padding-top:36px}}
.launcher.light{{background:linear-gradient(135deg,#e9edf2,#cfd8e3)}} .launcher.light span,.launcher.light h4,.launcher.light .ctxlabel{{color:#3b4350}}
.launcher.dark{{background:linear-gradient(135deg,#202428,#121417)}}
.launcher.themed{{background:linear-gradient(135deg,#2a3a2e,#18221b)}}
.ctxlabel{{position:absolute;top:10px;left:20px;font-size:12px;color:var(--muted)}}
.cell{{display:flex;flex-direction:column;align-items:center;gap:6px}} .cell span{{font-size:11px;color:var(--muted)}}
.ai{{position:relative;overflow:hidden;box-shadow:0 2px 6px rgba(0,0,0,.35)}} .ai svg{{display:block;width:100%;height:100%}}
.safe{{display:flex;gap:20px;align-items:center}} .safe svg{{width:216px;height:216px;flex:none}}
.concept{{margin:0;background:var(--surface);border:1px solid var(--outline);border-radius:12px;padding:16px;width:380px;display:grid;grid-template-columns:140px 1fr;gap:10px 14px}}
.cbox svg{{width:140px;height:140px;display:block;border-radius:24px}} .csmall svg{{width:48px;height:48px;border-radius:50%;display:block}}
.concept figcaption{{grid-column:1/3;color:var(--muted);font-size:13px}} .concept b{{display:block;color:var(--text);margin-bottom:2px}}
.wm{{background:var(--surface);border-radius:12px;padding:28px;display:flex;flex-direction:column;gap:28px}}
.wm .w svg{{height:40px}} .wm .l svg{{height:52px}} .wm .l2 svg{{height:26px}} .wm .y{{background:var(--y);padding:20px;border-radius:8px;width:max-content}} .wm .y svg{{height:52px;display:block}}
.wm .m{{display:flex;gap:24px;align-items:flex-end}} .wm .m svg{{display:block}}
.ill{{margin:0;width:380px;background:var(--bg);border:1px solid var(--outline);border-radius:12px;padding:16px}}
.ill svg{{width:100%;height:auto;display:block}} .ill figcaption{{display:flex;flex-direction:column;gap:2px;margin-top:8px;font-size:13px}} .ill i{{color:var(--muted)}}
.banner{{display:flex;gap:12px;align-items:flex-start;border-radius:12px;padding:14px;width:380px;border:1px solid var(--outline);background:var(--surface)}}
.banner.bad{{background:var(--errc);border-color:var(--err)}} .banner .bi{{width:24px;height:24px;flex:none}} .banner span{{display:block;color:var(--muted);font-size:13px}}
.okc{{color:var(--ok)}} .errc{{color:var(--err)}}
.splash{{display:flex;gap:24px;align-items:center}} .phone{{width:200px;height:400px;background:var(--bg);border:2px solid var(--outline);border-radius:28px;display:flex;align-items:center;justify-content:center;flex:none}}
.circle{{width:120px;height:120px;border-radius:50%;overflow:hidden;outline:1px dashed #3a3f46}} .circle svg{{width:100%;height:100%;display:block}}
.sw{{width:182px;background:var(--surface);border-radius:10px;padding:10px;display:flex;flex-direction:column;gap:2px;font-size:13px}}
.chip{{height:54px;border-radius:6px;border:1px solid var(--outline);margin-bottom:6px}} .sw span{{color:var(--muted);font-size:12px}}
</style></head><body><main>
<h1>Bunker</h1><p>Air-gapped cold signer for BNB Smart Chain. Brand sheet: every image on this page is the SVG source the Android drawables are generated from.</p>

<h2>Launcher icon (adaptive, 48 / 96 / 192 px)</h2>
{light}{dark}{themed}
<h2>Safe zone</h2>{safe}

<h2>Mark concepts</h2><div class="row">{concepts}</div>

<h2>Wordmark and lockup</h2>
<div class="wm"><div class="w">{wordmark}</div><div class="l">{lockup}</div><div class="l2">{lockup}</div><div class="y">{lockup_y}</div>
<div class="m"><div style="width:48px">{mark}</div><div style="width:24px">{mark}</div><div style="width:16px">{mark}</div><p>Mark: 48, 24 and 16 px (minimum)</p></div></div>

<h2>Illustrations</h2><div class="row">{illus}</div>

<h2>Air-gap banner icons (24 dp)</h2>
<div class="row"><div class="row end">{sealed}</div><div class="row end">{exposed}</div></div>
<div class="row" style="margin-top:16px">{banners}</div>

<h2>Splash screen</h2>{splash}

<h2>Palette</h2><div class="row">{swatches}</div>
</main></body></html>
"""


def main():
    do_check = "--check" in sys.argv
    bad = 0
    for src_name, out_name in OUTPUTS.items():
        src = os.path.join(BRAND, "svg", src_name)
        xml_text = to_vector(src, out_name)
        open(os.path.join(RES, out_name + ".xml"), "w").write(xml_text)
        if do_check:
            diff = check(src, xml_text)
            flag = "OK" if diff == 0 else "DIFF"
            bad += diff != 0
            print("%-4s %-26s -> %s.xml (%d px differ)" % (flag, src_name, out_name, diff))
    preview()
    print("wrote %d drawables and brand/preview.html" % len(OUTPUTS))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
