"""Observe the original longlife portrait backing without starting the game.

The saved context is compatible with framework/tools/catalogs/native-ui-gdi.mjs. The actual native
draw is opaque; its three used indices never map to the helper's key 1, so the
helper's keyed and opaque full-image observations are identical.
"""
import collections
import hashlib
import json
import platform
import struct
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
HELPER = ROOT / 'tests/tools/original/export-native-ui-gdi.py'
scope = {'__file__': str(HELPER), '__name__': 'faceback_gdi_helpers'}
exec(compile(HELPER.read_text(encoding='utf8').split("if '--shell' in sys.argv:")[0], str(HELPER), 'exec'), scope)
palette, translate, original_path = (scope[key] for key in ('palette', 'translate', 'path'))
digest = lambda value: hashlib.sha256(value).hexdigest()
compact = lambda value: json.dumps(value, separators=(',', ':'), sort_keys=True).encode()
resource = 'install/bmp/faceback.bmp'
hud = 'install/bmp/pm06a010.bmp'
overview = json.loads((ROOT / 'tests/fixtures/original-native-overview-gdi.json').read_text(encoding='utf8'))
exe = (ROOT / 'research/original/N2Game.exe').read_bytes()
assert digest(exe) == overview['sourceSha256']
pe = struct.unpack_from('<I', exe, 60)[0]
base = struct.unpack_from('<I', exe, pe + 52)[0]
sections = pe + 24 + struct.unpack_from('<H', exe, pe + 20)[0]


def code(address, size):
    rva = address - base
    for i in range(struct.unpack_from('<H', exe, pe + 6)[0]):
        at = sections + i * 40
        length = struct.unpack_from('<I', exe, at + 16)[0]
        start = struct.unpack_from('<I', exe, at + 12)[0]
        raw = struct.unpack_from('<I', exe, at + 20)[0]
        if start <= rva and rva + size <= start + length:
            return {'address': f'0x{address:08x}', 'bytes': exe[raw + rva - start:raw + rva - start + size].hex()}
    raise ValueError(f'Unmapped instruction span {address:x}')


assert code(0x408bd0, 9)['bytes'] == '833d9cb8490002751c'
assert code(0x408beb, 10)['bytes'] == '6a22681d020000ff5004'
raw = original_path(resource).read_bytes()
width, height = struct.unpack_from('<ii', raw, 18)
pitch = (width + 3) & ~3
start = struct.unpack_from('<I', raw, 10)[0]
pixels = b''.join(raw[start + y * pitch:start + y * pitch + width] for y in reversed(range(height)))
counts = collections.Counter(pixels)
assert (width, height) == (88, 113) and set(counts) == {232, 237, 245}
own = palette(resource)
target = palette(hud)
targets = [bytearray(row['rgba']) for row in overview['palettes']]
seen = {digest(colors) for colors in targets}
empty = palette('install/bmp/empty.bmp')
initial_contexts = 0
for meta in overview['maps'].values():
    for context in meta['characters']:
        colors = bytearray(overview['palettes'][context['palette']]['rgba'])
        colors[162 * 4:202 * 4] = empty[162 * 4:202 * 4]
        key = digest(colors)
        if key not in seen:
            seen.add(key)
            targets.append(colors)
        initial_contexts += 1

matrix = []
with tempfile.TemporaryDirectory(prefix='virtual-life-faceback-gdi-') as directory:
    temporary = Path(directory).resolve()
    assert temporary.parent == Path(tempfile.gettempdir()).resolve()
    strip = temporary / 'palette.bmp'
    strip.write_bytes(
        struct.pack('<2sIHHI', b'BM', 1334, 0, 0, 1078)
        + struct.pack('<IiiHHIIiiII', 40, 256, 1, 1, 8, 0, 256, 0, 0, 256, 0)
        + bytes(value for i in range(256) for value in [own[i * 4 + 2], own[i * 4 + 1], own[i * 4], 0])
        + bytes(range(256)))
    scope['path'] = lambda name: strip if name == 'faceback-palette-strip' else original_path(name)
    for colors in targets:
        observation = translate('faceback-palette-strip', colors)
        mapping = dict(observation['indexMap'])
        used = [[i, mapping[i], *colors[mapping[i] * 4:mapping[i] * 4 + 4]] for i in sorted(counts)]
        assert all(i == mapped and rgba == list(target[i * 4:i * 4 + 4]) for i, mapped, *rgba in used)
        matrix.append({'targetPaletteSha256': digest(colors), 'used': used})

observed = translate(resource, target)
checks = []
for name, colors in [('hud', target), ('actor-installed', targets[0]), ('actor-not-yet-installed', targets[-1])]:
    full = translate(resource, colors)
    assert full['rgbaSha256'] == observed['rgbaSha256']
    assert full['mappedIndicesSha256'] == digest(pixels)
    checks.append({'name': name, 'targetPaletteSha256': digest(colors), **full})


def indexed(name):
    data = original_path(name).read_bytes()
    w, h = struct.unpack_from('<ii', data, 18)
    at = struct.unpack_from('<I', data, 10)[0]
    row = (w + 3) & ~3
    return w, h, b''.join(data[at + y * row:at + y * row + w] for y in reversed(range(h)))


right_width, _, right = indexed('install/bmp/pm06a012.bmp')
masks = []
for character, actor in enumerate(overview['characters']):
    pw, ph, portrait = indexed(actor['face'])
    visible = []
    samples = {}
    for y in range(height):
        for x in range(width):
            if right[(y + 34) * right_width + x + 29] != 1:
                continue
            if 0 <= y - 1 < ph and x < pw and portrait[(y - 1) * pw + x] != 1:
                continue
            index = pixels[y * width + x]
            visible.append(index)
            samples.setdefault(index, [x + 541, y + 34, *target[index * 4:index * 4 + 4]])
    masks.append({'character': character, 'portrait': actor['face'], 'visiblePixels': len(visible),
        'visibleIndexCounts': [list(pair) for pair in sorted(collections.Counter(visible).items())],
        'samples': [samples[i] for i in sorted(samples)]})

evidence = {
    'formatVersion': 1,
    'sourceSha256': digest(exe),
    'platform': platform.platform(),
    'method': 'Actual offscreen LoadImageA(0x2010) and StretchBlt(SRCCOPY) with the original palette. No original process, window, or display-mode change. Modern Windows GDI baseline, not a Win9x capture.',
    'draw': {'selectorAddress': '0x0049b89c', 'selectorValue': 2, 'resource': resource, 'x': 541, 'y': 34, 'width': width, 'height': height, 'opaque': True, 'beforeHud': True},
    'sourceInstructions': [code(address, size) for address, size in [
        (0x4083d8, 51), (0x408b19, 145), (0x408bd0, 139),
        (0x456d30, 149), (0x45cf40, 434), (0x45d150, 265)]],
    'sourceIndexCounts': [list(pair) for pair in sorted(counts.items())],
    'coverage': {
        'sourcePaletteSha256': digest(own),
        'overviewFixtureSha256': digest((ROOT / 'tests/fixtures/original-native-overview-gdi.json').read_bytes()),
        'actorInstalledPalettes': len(overview['palettes']),
        'actorNotYetInstalledLogicalContexts': initial_contexts,
        'uniqueTargetPalettes': len(targets),
        'gdiStripObservations': len(matrix),
        'translationMatrixSha256': digest(compact(matrix)),
        'allUsedIndicesIdentity': True,
        'allUsedColorsEqualHudPalette': True,
    },
    'fullImageCrossChecks': checks,
    'portraitMasks': masks,
    'contexts': {'faceback': {'basePalette': hud, 'targetPalette': list(target),
        'targetPaletteSha256': digest(target), 'images': {resource: observed}}},
}
destination = ROOT / 'tests/fixtures/original-hud-faceback.json'
if '--check' in sys.argv:
    assert json.loads(destination.read_text(encoding='utf8')) == evidence, 'Original faceback GDI evidence changed'
else:
    destination.write_text(json.dumps(evidence, indent=2) + '\n', encoding='utf8')
print(json.dumps({'checked': '--check' in sys.argv, 'palettes': len(targets), 'fullImageChecks': len(checks), 'rgbaSha256': observed['rgbaSha256']}))
