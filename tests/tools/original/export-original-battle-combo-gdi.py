"""Re-observe the two public ordinary-battle combo cards through Windows GDI.

Only context 6:1:27:0 and kbe11/kbb01 are sampled. Construction colors are
reassembled from original PE-selected assets and checked against the retained
independent palette fixture. --check always performs new offscreen GDI calls.
No original process, GUI, or display-mode change is involved.
"""

import argparse
import hashlib
import importlib.util
import json
import platform
import sys
from pathlib import Path


sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[3]
OUTPUT = ROOT / 'tests/fixtures/original-battle-combo-gdi.json'
HELPER = ROOT / 'tests/tools/original/export-native-ui-gdi.py'
PALETTE_TOOL = ROOT / 'tests/tools/original/export-original-battle-portraits-gdi.py'
PALETTE_FIXTURE = ROOT / 'tests/fixtures/original-battle-portraits-gdi.json'
SOURCE = ROOT / 'research/original/N2Game.exe'
SOURCE_SHA256 = 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0'
CONTEXT = '6:1:27:0'
RESOURCES = ['install/pm0e/kbe11.bmp', 'install/pm0e/kbb01.bmp']


def digest(data):
    return hashlib.sha256(data).hexdigest()


def export():
    source_bytes = SOURCE.read_bytes()
    assert digest(source_bytes) == SOURCE_SHA256
    # Load only the existing helper definitions; do not run its unrelated UI
    # exporters or overwrite their frozen catalogs/fixtures.
    scope = {'__file__': str(HELPER), '__name__': 'battle_combo_gdi_helpers'}
    definitions = HELPER.read_text(encoding='utf8').split("if '--shell' in sys.argv:", 1)[0]
    exec(compile(definitions, str(HELPER), 'exec'), scope)
    spec = importlib.util.spec_from_file_location('battle_palette_evidence', PALETTE_TOOL)
    palette_tool = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(palette_tool)
    selection, evidence = palette_tool.original_evidence(source_bytes, scope['manifest'])
    palette = scope['palette']
    original_path = scope['path']
    construction = [
        (selection['backgrounds'][6], 0, 255),
        (selection['panelPalette'], 142, 161),
        (selection['cardPalette'], 202, 254),
        (selection['enemyActors'][0], 102, 141),
        (selection['actors'][1][27], 162, 201),
    ]
    colors = bytearray([0, 0, 0, 255] * 256)
    construction_sources = []
    for resource, first, last in construction:
        raw = original_path(resource).read_bytes()
        expected = scope['manifest']['resources'][resource]['sha256']
        assert digest(raw) == expected
        source_colors = palette(resource)
        colors[first * 4:(last + 1) * 4] = source_colors[first * 4:(last + 1) * 4]
        construction_sources.append({'resource': resource, 'first': first, 'last': last,
                                     'sourceSha256': expected, 'paletteSha256': digest(source_colors)})
    palette_bytes = PALETTE_FIXTURE.read_bytes()
    retained = json.loads(palette_bytes)
    observed_palette = retained['palettes'][retained['contexts'][CONTEXT]['palette']]
    assert list(colors) == observed_palette['rgba']
    assert digest(colors) == observed_palette['sha256']
    images = {}
    for resource in RESOURCES:
        observation = scope['translate'](resource, colors)
        assert observation['sourceSha256'] == scope['manifest']['resources'][resource]['sha256']
        assert observation['destinationColorKey'] == 1
        observation['sourcePaletteSha256'] = digest(palette(resource))
        images[resource] = observation
    return {
        'formatVersion': 1, 'sourceSha256': SOURCE_SHA256, 'context': CONTEXT,
        'platform': platform.platform(),
        'helperPath': HELPER.relative_to(ROOT).as_posix(), 'helperSha256': digest(HELPER.read_bytes()),
        'palette': {'rgba': list(colors), 'sha256': digest(colors),
                    'constructionSources': construction_sources,
                    'sourceFixture': PALETTE_FIXTURE.relative_to(ROOT).as_posix(),
                    'sourceFixtureSha256': digest(palette_bytes)},
        'images': images,
        'sourceEvidence': {'paletteCalls': evidence['calls'][:5],
                           'retainedBitmapConstructionCall': evidence['calls'][6],
                           'gdiLoadCalls': evidence['calls'][-2:]},
        'method': 'Actual LoadImageA(0x2010) and StretchBlt(SRCCOPY) into an offscreen 8-bit DIB using the original construction palette, then numeric destination key 1. Full real BMP images are observed; no synthetic palette strip or product pixel decoder is used.',
        'limits': ['Modern Windows offscreen GDI baseline, not a historical Win9x screen capture.',
                   'Only the two public-route combo cards and context 6:1:27:0 are sampled.'],
    }


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true', help='re-observe GDI and compare without writing')
    args = parser.parse_args()
    result = export()
    encoded = (json.dumps(result, ensure_ascii=False, separators=(',', ':')) + '\n').encode('utf8')
    if args.check:
        assert OUTPUT.read_bytes() == encoded, 'Original combo-card GDI observations differ; review before regenerating'
    else:
        OUTPUT.write_bytes(encoded)
    print(json.dumps({'verified': True, 'context': CONTEXT, 'images': len(result['images']),
                      'fixtureSha256': digest(encoded), 'check': args.check}), flush=True)
