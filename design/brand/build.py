#!/usr/bin/env python3
"""Generates the Mael logo set from code: SVG masters, favicon, PWA, Windows and Android icons.

    python3 design/brand/build.py

Needs: fonttools + brotli (pip), Pillow, and Node with Playwright's Chromium for rasterising.
Text is converted to outlines, so no font is needed to display the logos.
Fonts: Bricolage Grotesque (SIL OFL 1.1, see web/static/fonts/Bricolage-LICENSE.txt).
"""
import json, os, subprocess, sys, tempfile
from pathlib import Path
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen

ROOT = Path(__file__).resolve().parents[2]
BRAND = ROOT / 'design' / 'brand'
STATIC = ROOT / 'web' / 'static'
FONT = os.environ.get('BRICOLAGE_TTF', str(BRAND / 'src' / 'BricolageGrotesque.ttf'))

GOLD_DARK, GOLD_LIGHT = '#FFD36B', '#F0A800'
INK_DARK, INK_LIGHT = '#EDEDEB', '#1F1F1D'
GRAD = ('<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">'
        '<stop offset="0" stop-color="#8FA2FF"/><stop offset="1" stop-color="#6E58D8"/></linearGradient></defs>')

# Tile (64 x 64): the stack icon with its bars turned 90 degrees clockwise; the gold dot keeps its place.
def tile_content(dot=(53.5, 11.5, 4.6)):
    return ('<g transform="rotate(90 32 33.25)">'
            '<rect x="15" y="19" width="34" height="6.5" rx="3.25" fill="#fff"/>'
            '<rect x="15" y="30" width="26" height="6.5" rx="3.25" fill="#fff" fill-opacity=".8"/>'
            '<rect x="15" y="41" width="30" height="6.5" rx="3.25" fill="#fff" fill-opacity=".6"/></g>'
            f'<circle cx="{dot[0]}" cy="{dot[1]}" r="{dot[2]}" fill="#FFD36B"/>')

def tile_svg(size=64):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 64 64">{GRAD}'
            f'<rect width="64" height="64" rx="15" fill="url(#g)"/>{tile_content()}</svg>\n')

def bleed_svg(size, scale):
    """Full-bleed square (maskable and iOS icons): the OS applies the shape."""
    c = f'<g transform="translate(32 32) scale({scale}) translate(-32 -32)">{tile_content()}</g>'
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 64 64">{GRAD}'
            f'<rect width="64" height="64" fill="url(#g)"/>{c}</svg>\n')

# ---- text outlines
def load_font():
    f = TTFont(FONT)
    return instancer.instantiateVariableFont(f, {'wdth': 100, 'opsz': 36, 'wght': 700})

def outline(font, text, size, x, baseline, tracking=-0.04):
    gs, cmap, hmtx, upm = font.getGlyphSet(), font.getBestCmap(), font['hmtx'], font['head'].unitsPerEm
    s = size / upm
    d = []
    for ch in text:
        name = cmap[ord(ch)]
        pen = SVGPathPen(gs)
        gs[name].draw(TransformPen(pen, (s, 0, 0, -s, x, baseline)))
        d.append(pen.getCommands())
        x += hmtx[name][0] * s + tracking * size
    return ' '.join(d), x

def l_height(font):
    gs = font.getGlyphSet(); from fontTools.pens.boundsPen import BoundsPen
    bp = BoundsPen(gs); gs[font.getBestCmap()[ord('l')]].draw(bp)
    return bp.bounds[3] / font['head'].unitsPerEm

def bars_lockup(font, ink, gold, ratio=0.75):
    """Bars are the m (hanging, like the app icon); the name 'ael' sits on the first bar's bottom line."""
    H = 34
    size = ratio * H / l_height(font)
    base = 30  # bottom of the first bar
    bars = (f'<rect x="0" y="0" width="6.5" height="30" rx="3.25" fill="{ink}" fill-opacity=".6"/>'
            f'<rect x="12" y="0" width="6.5" height="26" rx="3.25" fill="{ink}" fill-opacity=".8"/>'
            f'<rect x="24" y="0" width="6.5" height="34" rx="3.25" fill="{ink}"/>'
            f'<circle cx="37.6" cy="-1.5" r="4.2" fill="{gold}"/>')
    d, end = outline(font, 'ael', size, 36.8, base)
    w = end + 1
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="-1 -7 {w + 1:.1f} 42.5" width="{(w + 1) * 3:.0f}" height="{42.5 * 3:.0f}">'
            f'{bars}<path d="{d}" fill="{ink}"/></svg>\n')

def tile_lockup(font, ink, ratio=0.75):
    S = 64
    size = ratio * S / l_height(font)
    d, end = outline(font, 'mael', size, 64 + 14, S - 4)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {end + 4:.1f} 64" width="{(end + 4) * 2:.0f}" height="128">{GRAD}'
            f'<rect width="64" height="64" rx="15" fill="url(#g)"/>{tile_content()}<path d="{d}" fill="{ink}"/></svg>\n')

# ---- Android vector drawables (108dp canvas, content inside the 66dp safe zone)
def rr(x, y, w, h, r):
    return (f'M{x + r},{y}H{x + w - r}A{r},{r} 0 0 1 {x + w},{y + r}V{y + h - r}A{r},{r} 0 0 1 {x + w - r},{y + h}'
            f'H{x + r}A{r},{r} 0 0 1 {x},{y + h - r}V{y + r}A{r},{r} 0 0 1 {x + r},{y}Z')

def circle_path(cx, cy, r):
    return f'M{cx - r},{cy}a{r},{r} 0 1 1 {2 * r},0a{r},{r} 0 1 1 {-2 * r},0Z'

def android_foreground(mono=False):
    k = 108 / 64 * 0.78
    off = 54 - 32 * k
    bar = lambda y, w, a: (f'<path android:pathData="{rr(15, y, w, 6.5, 3.25)}" android:fillColor="#FFFFFF" '
                           f'android:fillAlpha="{1 if mono else a}"/>')
    dotc = '#FFFFFF' if mono else '#FFD36B'
    return ('<?xml version="1.0" encoding="utf-8"?>\n'
            '<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
            '    android:width="108dp" android:height="108dp" android:viewportWidth="108" android:viewportHeight="108">\n'
            f'  <group android:translateX="{off:.3f}" android:translateY="{off:.3f}" android:scaleX="{k:.4f}" android:scaleY="{k:.4f}">\n'
            '    <group android:pivotX="32" android:pivotY="33.25" android:rotation="90">\n'
            f'      {bar(19, 34, 1)}\n      {bar(30, 26, 0.8)}\n      {bar(41, 30, 0.6)}\n'
            '    </group>\n'
            f'    <path android:pathData="{circle_path(53.5, 11.5, 4.6)}" android:fillColor="{dotc}"/>\n'
            '  </group>\n</vector>\n')

ANDROID_BG = ('<?xml version="1.0" encoding="utf-8"?>\n'
              '<shape xmlns:android="http://schemas.android.com/apk/res/android" android:shape="rectangle">\n'
              '    <gradient android:type="linear" android:angle="315" android:startColor="#8FA2FF" android:endColor="#6E58D8"/>\n'
              '</shape>\n')
ANDROID_ADAPTIVE = ('<?xml version="1.0" encoding="utf-8"?>\n'
                    '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
                    '    <background android:drawable="@drawable/ic_launcher_background"/>\n'
                    '    <foreground android:drawable="@drawable/ic_launcher_foreground"/>\n'
                    '    <monochrome android:drawable="@drawable/ic_launcher_monochrome"/>\n'
                    '</adaptive-icon>\n')

def write_ts(font):
    """web/src/lib/brand.ts: the wordmark outline for the Brand component (it recolours with the theme)."""
    size = 0.75 * 34 / l_height(font)
    d, end = outline(font, 'ael', size, 36.8, 30)
    out = ROOT / 'web' / 'src' / 'lib' / 'brand.ts'
    out.write_text('// Generated by design/brand/build.py. Do not edit.\n'
                   f"export const LOGO_VIEWBOX = '-1 -7 {end + 2:.1f} 42.5';\n"
                   f"export const LOGO_ASPECT = {(end + 2) / 42.5:.4f};\n"
                   f"export const LOGO_TEXT_PATH =\n  '{d}';\n")

def raster(jobs):
    """jobs: [(svg_path, out_png, px)] rendered with Chromium (transparent background)."""
    spec = json.dumps([[str(a), str(b), c] for a, b, c in jobs])
    js = r'''
const {chromium}=require('playwright');const fs=require('fs');
(async()=>{const jobs=JSON.parse(process.argv[1]);const b=await chromium.launch();
for(const [src,out,px] of jobs){const p=await b.newPage({viewport:{width:px,height:px},deviceScaleFactor:1});
const svg=fs.readFileSync(src,'utf8').replace(/ width="[^"]*" height="[^"]*"/,` width="${px}" height="${px}"`);
await p.setContent(`<style>html,body{margin:0;background:transparent}svg{display:block}</style>${svg}`);
await p.screenshot({path:out,omitBackground:true});await p.close();}
await b.close()})()'''
    env = dict(os.environ)
    root = subprocess.run(['npm', 'root', '-g'], capture_output=True, text=True).stdout.strip()
    env['NODE_PATH'] = root + os.pathsep + env.get('NODE_PATH', '')
    subprocess.run(['node', '-e', js, spec], check=True, env=env)

def main():
    from PIL import Image
    font = load_font()
    svg = BRAND / 'svg'; svg.mkdir(parents=True, exist_ok=True)
    (svg / 'mark.svg').write_text(tile_svg())
    (svg / 'logo-dark.svg').write_text(bars_lockup(font, INK_DARK, GOLD_DARK))
    (svg / 'logo-light.svg').write_text(bars_lockup(font, INK_LIGHT, GOLD_LIGHT))
    (svg / 'logo-tile-dark.svg').write_text(tile_lockup(font, INK_DARK))
    (svg / 'logo-tile-light.svg').write_text(tile_lockup(font, INK_LIGHT))
    (STATIC / 'favicon.svg').write_text(tile_svg())
    write_ts(font)

    tmp = Path(tempfile.mkdtemp())
    (tmp / 'bleed.svg').write_text(bleed_svg(512, 1.0))
    (tmp / 'maskable.svg').write_text(bleed_svg(512, 0.78))
    raster([
        (svg / 'mark.svg', tmp / 'm512.png', 512),
        (svg / 'mark.svg', tmp / 'm256.png', 256),
        (svg / 'mark.svg', tmp / 'm192.png', 192),
        (svg / 'mark.svg', tmp / 'm128.png', 128),
        (svg / 'mark.svg', tmp / 'm64.png', 64),
        (svg / 'mark.svg', tmp / 'm48.png', 48),
        (svg / 'mark.svg', tmp / 'm32.png', 32),
        (svg / 'mark.svg', tmp / 'm16.png', 16),
        (tmp / 'bleed.svg', tmp / 'ios180.png', 180),
        (tmp / 'maskable.svg', tmp / 'maskable512.png', 512),
        (tmp / 'bleed.svg', tmp / 'play512.png', 512),
    ])
    import shutil
    shutil.copy(tmp / 'm192.png', STATIC / 'icon-192.png')
    shutil.copy(tmp / 'm512.png', STATIC / 'icon-512.png')
    shutil.copy(tmp / 'maskable512.png', STATIC / 'icon-maskable-512.png')
    shutil.copy(tmp / 'ios180.png', STATIC / 'apple-touch-icon.png')
    big = Image.open(tmp / 'm256.png')
    big.save(STATIC / 'favicon.ico', sizes=[(16, 16), (32, 32), (48, 48)])

    win = BRAND / 'windows'; win.mkdir(exist_ok=True)   # file names Tauri expects in src-tauri/icons
    shutil.copy(tmp / 'm32.png', win / '32x32.png')
    shutil.copy(tmp / 'm128.png', win / '128x128.png')
    shutil.copy(tmp / 'm256.png', win / '128x128@2x.png')
    shutil.copy(tmp / 'm512.png', win / 'icon.png')
    big.save(win / 'icon.ico', sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])

    droid = BRAND / 'android'; droid.mkdir(exist_ok=True)
    (droid / 'ic_launcher_foreground.xml').write_text(android_foreground())
    (droid / 'ic_launcher_monochrome.xml').write_text(android_foreground(mono=True))
    (droid / 'ic_launcher_background.xml').write_text(ANDROID_BG)
    (droid / 'ic_launcher.xml').write_text(ANDROID_ADAPTIVE)
    shutil.copy(tmp / 'play512.png', droid / 'play-store-512.png')
    print('ok')

if __name__ == '__main__':
    main()
