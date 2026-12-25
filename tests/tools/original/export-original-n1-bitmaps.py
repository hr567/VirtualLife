"""Observe N1 indexed bitmap construction on modern Windows GDI."""
from pathlib import Path
import json
import sys

root = Path(__file__).resolve().parents[3]
helper = root / 'tests/tools/original/export-native-ui-gdi.py'
gdi = {'__file__': str(helper)}
exec(compile(helper.read_text(encoding='utf-8').split('def resources(value):')[0], str(helper), 'exec'), gdi)


def resource(name):
    return 'install/bmp/' + name + '.bmp'


def install(palette, name, first, last):
    if name:
        band = slice(first * 4, (last + 1) * 4)
        palette[band] = gdi['palette'](resource(name))[band]


def scene(pattern='', background=''):
    colors = gdi['palette'](resource('frame'))
    install(colors, pattern, 2, 21)
    install(colors, background, 22, 61)
    return colors


def observe(name, construction, display, color_key):
    asset = resource(name)
    result = gdi['translate'](asset, construction)
    return {
        'resource': asset, 'sourceSha256': result['sourceSha256'],
        'width': result['width'], 'height': result['height'], 'colorKey': color_key,
        'mappedIndicesSha256': result['mappedIndicesSha256'],
        'constructionPaletteSha256': gdi['digest'](construction),
        'display': [[src, dst, *display[dst * 4:dst * 4 + 3]] for src, dst in result['indexMap']],
    }


def portraits(pattern, background, left, right='', right_already_installed=False):
    left_palette = scene(pattern, background)
    if right_already_installed:
        install(left_palette, right, 142, 161)
    install(left_palette, left, 202, 221)
    display = left_palette.copy()
    install(display, right, 142, 161)
    result = {'left': observe(left, left_palette, display, 1)}
    if right:
        result['right'] = observe(right, display, display, 1)
    return result


rows = {
    # 22681 reloads PM285 when PM286 is already installed by 22680.
    'park': portraits('bug06', 'bg225', 'pm285', 'pm286', True),
    'parent': portraits('bug02', 'bg226', 'uwf02a', 'pf201b'),
    'campusMale': portraits('bug02', 'bg226', 'umf02a', 'plw202'),
    'campusFemale': portraits('bug02', 'bg226', 'uwf02a', 'plm202'),
    'dynamicExpression': portraits('bug06', 'bg253', 'umf02d'),
    'dialogueExpression': portraits('', '', 'umf01a', 'pm208c'),
}
backgrounds = {}
for pattern, name in [('bug01', n) for n in ('bg217', 'bg222', 'bg205', 'bg227')] + [
    ('bug06', 'bg222'), ('bug06', 'bg226'), ('bug02', 'bg222'), ('bug06', 'bg201'),
]:
    colors = scene(pattern, name)
    backgrounds[f'{pattern}/{name}'] = observe(name, colors, colors, None)
output = {
    'method': 'LoadImageA(0x2010) and StretchBlt(SRCCOPY) to an 8-bit DIB',
    'originalExeSha256': 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0',
    'portraits': rows, 'backgrounds': backgrounds,
}
path = root / 'tests/fixtures/original-n1-bitmaps-gdi.json'
if '--check' in sys.argv:
    assert json.loads(path.read_text(encoding='utf-8')) == output
else:
    path.write_text(json.dumps(output, indent=2) + '\n', encoding='utf-8')
print(f'{sum(len(sides) for sides in rows.values())} portraits and {len(backgrounds)} backgrounds')
