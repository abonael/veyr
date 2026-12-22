"""Cuts the fonts in fonts/ down to what the launcher shows and writes ui/fonts/*.woff.
Needs fontTools, Montserrat and Noto Sans CJK. The results are in the source, so run it only after changing the texts."""
import json, re, subprocess, sys
from pathlib import Path
from fontTools import subset
from fontTools.ttLib import TTFont, TTCollection
from fontTools.varLib import instancer
OUT = Path('ui/fonts'); G = Path('/usr/share/fonts')
html = Path('dist/index.html').read_text()
start = html.index('const catalogs=') + 15
catalogs = json.JSONDecoder().raw_decode(html[start:])[0]
names = ''.join(re.search(r"const names=\{(.*?)\}", html)[1])
def chars(lang): return set(''.join(catalogs[lang].values()) + names)
def cut(font, text, name):
    if 'gvar' in font:
        for g in font.getGlyphOrder():
            if g not in font['gvar'].variations: font['gvar'].variations[g] = []
    o = subset.Options(); o.layout_features = ['*']; o.flavor = 'woff'; o.name_IDs = [0, 13, 14]; o.hinting = False; o.notdef_outline = True
    s = subset.Subsetter(o); s.populate(unicodes=sorted({ord(c) for c in text} | {0x20})); s.subset(font)
    subset.save_font(font, OUT / f'{name}.woff', o); print(name, (OUT / f'{name}.woff').stat().st_size)
latin = [chr(c) for r in [(0x20, 0x17f), (0x218, 0x21c), (0x2010, 0x2027), (0x2030, 0x203b)] for c in range(*r)] + list('€™→×−')
cut(instancer.instantiateVariableFont(TTFont('fonts/Archivo.ttf'), {'wght': (400, 800), 'wdth': (100, 125)}), latin, 'archivo')
cut(instancer.instantiateVariableFont(TTFont(next((G / 'truetype/google-fonts/ofl/montserrat').glob('Montserrat[[]*'))), {'wght': (400, 800)}), [chr(c) for c in range(0x400, 0x460)] + ['№'], 'montserrat')
for w in ['Regular', 'Medium', 'Bold']:
    cut(TTFont(f'fonts/Tajawal-{w}.ttf'), [chr(c) for c in range(0x600, 0x700)], 'tajawal-' + w.lower())
for lang, face in {'ja': 'JP', 'ko': 'KR', 'zh-CN': 'SC', 'zh-TW': 'TC'}.items():
    for w in ['Regular', 'Bold']:
        for f in TTCollection(str(G / f'opentype/noto/NotoSansCJK-{w}.ttc')).fonts:
            if f['name'].getDebugName(1).startswith(f'Noto Sans CJK {face}'):
                cut(f, {c for c in chars(lang) if ord(c) > 0x2fff or 0x1100 <= ord(c) < 0x1200}, f'noto-{face.lower()}-{w.lower()}'); break
