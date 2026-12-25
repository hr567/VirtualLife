"""Observe the original ordinary-battle VS portraits under the door palette.

Usage: python tests/tools/original/export-original-battle-versus-gdi.py [--check]

The original installs the complete left-door palette before constructing both
doors and all selected portraits. Mode 0 still loads BMPs through StretchBlt;
its surface allocation flags do not bypass the shared-palette conversion.
This is the established modern Windows offscreen GDI baseline, not a Win9x
display capture. It does not launch the original game or change display mode.
"""
import argparse
import collections
import hashlib
import json
import platform
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
OUTPUT = ROOT / 'tests/fixtures/original-battle-versus-gdi.json'
CATALOG = ROOT / 'framework/data/catalog/native-battle-versus-gdi.json'
HELPER = ROOT / 'tests/tools/original/export-native-ui-gdi.py'
SOURCE = ROOT / 'research/original/N2Game.exe'
SOURCE_SHA256 = 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0'
BROWSER_FIXTURE = ROOT / 'tests/fixtures/browser-battle.json'
digest = lambda data: hashlib.sha256(data).hexdigest()


def original_evidence(raw, manifest):
    assert digest(raw) == SOURCE_SHA256
    pe = struct.unpack_from('<I', raw, 0x3c)[0]
    optional = pe + 24
    base = struct.unpack_from('<I', raw, optional + 28)[0]
    section = optional + struct.unpack_from('<H', raw, pe + 20)[0]

    def code(address, length):
        rva = address - base
        for index in range(struct.unpack_from('<H', raw, pe + 6)[0]):
            at = section + index * 40
            start, size, offset = struct.unpack_from('<III', raw, at + 12)
            if start <= rva and rva + length <= start + size:
                return raw[offset + rva - start:offset + rva - start + length]
        raise ValueError(f'Unmapped original address {address:08X}')

    def pointer(address):
        target = struct.unpack('<I', code(address, 4))[0]
        name = code(target, 128).split(b'\0', 1)[0].decode('gbk').replace('\\', '/').lower()
        return next(resource for resource in [name, 'install/' + name, 'cd/data/' + name, 'cd/' + name]
                    if resource in manifest['resources'])

    selection = {
        'doors': [pointer(0x4831fc + n * 4) for n in range(2)],
        'enemies': [pointer(0x482dfc + n * 4) for n in range(15)],
        'players': [[pointer(0x48bc4c + (sex * 29 + n) * 4) for n in range(29)] for sex in range(2)],
    }
    calls = [
        ('install complete left-door palette before any VS bitmap', 0x434937, 0x456cd0),
        ('enemy mode-0 bitmap constructor', 0x434972, 0x458830),
        ('young player mode-0 bitmap constructor', 0x4349df, 0x458830),
        ('middle player mode-0 bitmap constructor', 0x434a35, 0x458830),
        ('older player mode-0 bitmap constructor', 0x434a87, 0x458830),
        ('unemployed player mode-0 bitmap constructor', 0x434adc, 0x458830),
        ('career player mode-0 bitmap constructor', 0x434b29, 0x458830),
        ('door mode-0 bitmap constructor', 0x434b74, 0x458830),
        ('enemy numeric destination key', 0x434988, 0x458b20),
        ('player numeric destination key', 0x434b40, 0x458b20),
        ('door numeric destination key', 0x434b8b, 0x458b20),
        ('bitmap constructor shared loader', 0x45884a, 0x4589c0),
        ('bitmap shared GDI constructor', 0x458a03, 0x45cf40),
        ('all allocation modes converge on GDI copy', 0x45d07b, 0x45d150),
    ]
    instructions = []
    for label, address, target in calls:
        data = code(address, 5)
        assert data[0] == 0xe8 and address + 5 + struct.unpack_from('<i', data, 1)[0] == target, label
        instructions.append({'label': label, 'address': f'{address:08X}',
                             'target': f'{target:08X}', 'bytes': data.hex()})
    assert code(0x4348d6, 2) == b'\x33\xf6'  # ESI = constructor mode 0.
    assert code(0x434960, 1) == b'\x56'       # push ESI for enemy constructor.
    assert code(0x434b6e, 2) == b'\x6a\x00'  # push 0 for each door constructor.
    # Pin the relevant bodies as well as individual calls: the palette install
    # precedes all constructors, and no later VS palette install occurs.
    ranges = [
        ('complete VS routine', 0x4348b0, 0x434e9e),
        ('full palette install', 0x456cd0, 0x456d30),
        ('bitmap mode allocation and converged copy', 0x45cf40, 0x45d150),
        ('GDI copy including StretchBlt', 0x45d150, 0x45d260),
    ]
    return selection, {
        'calls': instructions,
        'ranges': [{'label': label, 'start': f'{start:08X}', 'endExclusive': f'{end:08X}',
                    'bytesSha256': digest(code(start, end - start))} for label, start, end in ranges],
        'modeZeroInstructions': [{'address': f'{address:08X}', 'bytes': code(address, length).hex()}
                                 for address, length in [(0x4348d6, 2), (0x434960, 1), (0x434b6e, 2)]],
        'staticInterpretation': [
            '00434937 installs the complete left-door palette before enemy, player, and both door BMP constructors.',
            'All these constructors use mode 0; modes 0, 1, and 2 select allocation capabilities and converge on 0045D07B -> 0045D150 -> StretchBlt at 0045D224.',
            'Each destination surface receives numeric color key 1 after conversion, including both doors.',
            'The closed-door frame draws the enemy at (23,24) and the player at (523,347), then performs its final flip before returning.',
            'The caller installs the main-battle background palette after the VS routine returns; that later surface lifecycle is outside this fixture.',
        ],
    }


def observe():
    scope = {'__file__': str(HELPER), '__name__': 'battle_versus_gdi_helpers'}
    exec(compile(HELPER.read_text(encoding='utf8').split("if '--shell' in sys.argv:")[0],
                 str(HELPER), 'exec'), scope)
    palette, translate, path = (scope[key] for key in ['palette', 'translate', 'path'])
    manifest, rules = scope['manifest'], scope['rules']['battle']['rendering']
    selection, evidence = original_evidence(SOURCE.read_bytes(), manifest)
    assert selection['doors'] == [row['resource'] for row in rules['versusDoors']]
    assert selection['enemies'] == [row['resource'] for row in rules['versusEnemyPortraits']]
    assert selection['players'] == [[row['resource'] for row in sex] for sex in rules['versusPlayerPortraits']]
    resources = selection['doors'] + selection['enemies'] + sum(selection['players'], [])
    assert len(resources) == len(set(resources)) == 75
    target_resource = selection['doors'][0]
    target = palette(target_resource)
    images = {}
    for resource in resources:
        raw = path(resource).read_bytes()
        assert digest(raw) == manifest['resources'][resource]['sha256'], resource
        observed = translate(resource, target)
        width, height = observed['width'], observed['height']
        pitch = (width + 3) & ~3
        start = struct.unpack_from('<I', raw, 10)[0]
        original = b''.join(raw[start + y * pitch:start + y * pitch + width] for y in reversed(range(height)))
        colors, mapping = palette(resource), dict(observed['indexMap'])
        counts = collections.Counter(original)

        def rgba(index, colors):
            return None if index == 1 else list(colors[index * 4:index * 4 + 4])

        direct = sum(count for before, count in counts.items()
                     if rgba(before, target) != rgba(mapping[before], target))
        own = sum(count for before, count in counts.items()
                  if rgba(before, colors) != rgba(mapping[before], target))
        keys = sum(count for before, count in counts.items() if (before == 1) != (mapping[before] == 1))
        first = next(({'x': at % width, 'y': at // width, 'source': before,
                       'destination': mapping[before], 'expectedRgba': rgba(mapping[before], target),
                       'rawSharedRgba': rgba(before, target)} for at, before in enumerate(original)
                      if rgba(before, target) != rgba(mapping[before], target)), None)
        images[resource] = {**observed,
            'sparseIndexMap': [[before, after] for before, after in observed['indexMap'] if before != after],
            'sourceIndexCounts': [[index, count] for index, count in sorted(counts.items())],
            'directSharedDifferencePixels': direct, 'ownRgbaDifferencePixels': own,
            'keyDifferencePixels': keys, 'firstDifference': first}
    case = json.loads(BROWSER_FIXTURE.read_text(encoding='utf8'))['state']['pending']['state']
    input = {key: case['input'][key] for key in ['sex', 'stage', 'career']}
    portrait = (25 if input['stage'] < 2 else 26 if input['stage'] < 4 else
                27 if input['stage'] == 4 else 28 if input['career'] < 0 else input['career'])
    return {
        'formatVersion': 1, 'sourceSha256': SOURCE_SHA256, 'sourceEvidence': evidence,
        'platform': platform.platform(), 'helperSha256': digest(HELPER.read_bytes()),
        'method': __doc__,
        'palette': {'resource': target_resource, 'sourceSha256': digest(path(target_resource).read_bytes()),
                    'rgba': list(target)},
        'selection': selection, 'images': images,
        'fixtureCase': {'source': 'tests/fixtures/browser-battle.json',
                        'sourceSha256': digest(BROWSER_FIXTURE.read_bytes()), 'input': input,
                        'enemy': case['enemy'], 'playerPortrait': portrait,
                        'resources': [selection['enemies'][case['enemy']], selection['players'][input['sex']][portrait]]},
        'totals': {'resources': len(images), 'doors': 2, 'enemies': 15, 'players': 58,
                   'pixels': sum(row['width'] * row['height'] for row in images.values()),
                   'nonIdentityResources': sum(bool(row['sparseIndexMap']) for row in images.values()),
                   'visiblyAffectedResources': sum(row['directSharedDifferencePixels'] > 0 for row in images.values()),
                   'directSharedDifferencePixels': sum(row['directSharedDifferencePixels'] for row in images.values()),
                   'ownRgbaDifferencePixels': sum(row['ownRgbaDifferencePixels'] for row in images.values()),
                   'keyDifferencePixels': sum(row['keyDifferencePixels'] for row in images.values())},
        'limits': [
            'The observations use modern Windows offscreen GDI, not an original Win9x display capture.',
            'All 75 original VS-table resources are observed; main-battle artwork and four-expression portraits are outside this scope.',
            'The browser fixture is a saved controlled battle state, not evidence of a naturally walked gameplay route.',
            'Complete used-index maps retain numeric aliases even when their display RGB is equal.',
            'No original executable process, GUI, display-mode change, product renderer, or gameplay RNG is used.',
        ],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true', help='Re-observe and compare without writing the fixture')
    args = parser.parse_args()
    result = observe()
    catalog = {'sourceSha256': result['sourceSha256'], 'indexMaps': {
        resource: image['sparseIndexMap'] for resource, image in result['images'].items()
        if image['sparseIndexMap']}}
    for destination, value in [(OUTPUT, result), (CATALOG, catalog)]:
        if args.check:
            if json.loads(destination.read_text(encoding='utf8')) != value:
                raise SystemExit(f'Original battle VS GDI output differs: {destination}; regenerate and review.')
        else:
            destination.write_text(json.dumps(value, separators=(',', ':')) + '\n', encoding='utf8')
    print(json.dumps({'verified': args.check, **result['totals'],
                      'runtimeIndexMaps': len(catalog['indexMaps']), 'fixtureCase': result['fixtureCase']}))


if __name__ == '__main__':
    main()
