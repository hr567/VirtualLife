"""Observe original map overlay BMP conversions without starting the game GUI.

Usage: python tests/tools/original/export-original-map-overlay-gdi.py [--check]

The original level, spirit-description and mission routines construct temporary
BMP surfaces under the current map palette, set destination key 1, and destroy
them before returning. FLC overlays copy indices and do not install their own
palette. This script measures the BMP path using the established modern Windows
offscreen GDI baseline; it is not a historical Windows display capture.
"""
import argparse
import collections
import hashlib
import json
import platform
import struct
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
OUTPUT = ROOT / 'tests/fixtures/original-map-overlay-gdi.json'
HELPER = ROOT / 'tests/tools/original/export-native-ui-gdi.py'
MAP_FIXTURE = ROOT / 'tests/fixtures/original-map-gdi.json'
SOURCE = ROOT / 'research/original/N2Game.exe'
SOURCE_SHA256 = 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0'
RESOURCES = [
    *(f'cd/data/spirit/sen-0{i}.bmp' for i in range(1, 6)),
    'install/bmp/letter1.bmp', 'install/bmp/mission.bmp',
    'install/bmp/pm0e11.bmp', 'install/bmp/pm0e12.bmp',
]
CORRECTED = {f'cd/data/spirit/sen-0{i}.bmp' for i in [3, 4, 5]}
digest = lambda data: hashlib.sha256(data).hexdigest()


def original_evidence(raw):
    """Retain PE-checked construction/destruction and direct-copy instructions."""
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
        raise ValueError(f'Unmapped original instructions {address:08X}')

    calls = [
        ('level bitmap constructor', 0x424b6e, 0x458830),
        ('level numeric destination key', 0x424b84, 0x458b20),
        ('level bitmap destructor', 0x424e58, 0x458860),
        ('spirit description bitmap constructor', 0x41ef7b, 0x458830),
        ('spirit description numeric destination key', 0x41ef95, 0x458b20),
        ('spirit description bitmap destructor', 0x41f4fe, 0x458860),
        ('mission paper bitmap constructor', 0x41a860, 0x458830),
        ('mission letter bitmap constructor', 0x41a8af, 0x458830),
        ('mission paper bitmap destructor', 0x41aa2d, 0x458860),
        ('mission letter bitmap destructor', 0x41aa41, 0x458860),
        ('mission close bitmap constructor', 0x41ab34, 0x458830),
        ('mission close bitmap destructor', 0x41ad8a, 0x458860),
        ('mission open bitmap constructor', 0x41ae7f, 0x458830),
        ('mission open bitmap destructor', 0x41b082, 0x458860),
        ('bitmap shared GDI constructor', 0x458a03, 0x45cf40),
    ]
    result = []
    for label, address, target in calls:
        data = code(address, 5)
        assert data[0] == 0xe8 and address + 5 + struct.unpack_from('<i', data, 1)[0] == target
        result.append({'label': label, 'address': f'{address:08X}',
                       'target': f'{target:08X}', 'bytes': data.hex()})
    # 004586F3/004586FB copy decoded indices into the destination surface.
    assert code(0x4586f3, 2) == b'\xf3\xa5'
    assert code(0x4586fb, 2) == b'\xf3\xa4'
    ranges = [('level', 0x424ae0, 0x424e79),
              ('spirit appearance and description', 0x41ea10, 0x41f570),
              ('spirit departure', 0x420030, 0x4201ff),
              ('mission paper', 0x41a4a0, 0x41aa66),
              ('mission close', 0x41aa70, 0x41adab),
              ('mission open', 0x41adb0, 0x41b0b7),
              ('FLC index copy', 0x458610, 0x45874a)]
    return {'calls': result, 'ranges': [
        {'label': label, 'start': f'{start:08X}', 'endExclusive': f'{end:08X}',
         'bytesSha256': digest(code(start, end - start))} for label, start, end in ranges
    ], 'flicCopyInstructions': [
        {'address': f'{address:08X}', 'bytes': code(address, 2).hex()}
        for address in [0x4586f3, 0x4586fb]
    ], 'staticInterpretation': [
        'The level, spirit-description and three mission routines do not install a BMP/FLC display palette.',
        'They construct their BMPs locally, set numeric destination key 1, and destroy them before returning.',
        'Their map-redraw calls can advance map palette cycles; actor and portrait changes do not occur inside these blocking loops.',
        'The FLC decoder copies indices directly; its object palette field is not an automatic display-palette install.',
    ]}


def observe():
    # Import only the existing native GDI primitives, before its generator body.
    scope = {'__file__': str(HELPER), '__name__': 'map_overlay_gdi_helpers'}
    exec(compile(HELPER.read_text(encoding='utf8').split("if '--shell' in sys.argv:")[0],
                 str(HELPER), 'exec'), scope)
    palette, translate, path = (scope[key] for key in ['palette', 'translate', 'path'])
    fixture = json.loads(MAP_FIXTURE.read_text(encoding='utf8'))
    assert fixture['sourceSha256'] == SOURCE_SHA256
    evidence = original_evidence(SOURCE.read_bytes())
    images, groups, group_ids = [], [], {}
    for resource in RESOURCES:
        raw = path(resource).read_bytes()
        assert digest(raw) == scope['manifest']['resources'][resource]['sha256']
        assert raw[:2] == b'BM' and struct.unpack_from('<HI', raw, 28) == (8, 0)
        width, height = struct.unpack_from('<ii', raw, 18)
        assert width > 0 and height > 0
        pitch = (width + 3) & ~3
        start = struct.unpack_from('<I', raw, 10)[0]
        pixels = b''.join(raw[start + y * pitch:start + y * pitch + width]
                          for y in reversed(range(height)))
        colors = bytes(palette(resource))
        sha = digest(colors)
        if sha not in group_ids:
            group_ids[sha] = len(groups)
            groups.append({'sha256': sha, 'rgba': list(colors)})
        images.append({'resource': resource, 'sha256': digest(raw), 'group': group_ids[sha],
                       'width': width, 'height': height,
                       'sourceIndexCounts': [[index, count] for index, count
                                             in sorted(collections.Counter(pixels).items())]})
    assert len(groups) == 2

    contexts = [dict(mapId=map_id, character=character, kind='ready', palette=row['palette'])
                for map_id, meta in fixture['maps'].items()
                for character, row in enumerate(meta['ready'])]
    contexts.extend(dict(mapId='acient', **{key: row[key] for key in
                    ['character', 'kind', 'first', 'second', 'sourceIndices', 'palette']})
                    for row in fixture['ancientCycles']['contexts'])
    palette_ids = sorted({row['palette'] for row in contexts})
    observations = {}
    with tempfile.TemporaryDirectory(prefix='virtual-life-map-overlay-gdi-') as temporary:
        for group, meta in enumerate(groups):
            colors = meta['rgba']
            strip = (struct.pack('<2sIHHI', b'BM', 14 + 40 + 1024 + 256, 0, 0, 14 + 40 + 1024)
                     + struct.pack('<IiiHHIIiiII', 40, 256, 1, 1, 8, 0, 256, 0, 0, 256, 0)
                     + bytes(v for i in range(256) for v in
                             [colors[i * 4 + 2], colors[i * 4 + 1], colors[i * 4], 0])
                     + bytes(range(256)))
            file = Path(temporary) / f'palette-{group}.bmp'
            file.write_bytes(strip)
            resource, sha = f'map-overlay-palette-{group}', digest(strip)
            scope['manifest']['resources'][resource] = {'sha256': sha}
            scope['objects'][sha] = {'path': str(file)}
            for index in palette_ids:
                result = translate(resource, bytearray(fixture['palettes'][index]['rgba']))
                assert [pair[0] for pair in result['indexMap']] == list(range(256))
                observations[f'{group}:{index}'] = [pair[1] for pair in result['indexMap']]

    full_checks = []
    full_contexts = [(map_id, character) for map_id in fixture['maps']
                     for character in [2, 5, 31, 48, 61]]
    for image in images:
        requested = list(full_contexts)
        if image['resource'] in CORRECTED:
            requested.extend([('study', 34), ('acient', 10), ('social', 59)])
        for map_id, character in requested:
            index = fixture['maps'][map_id]['ready'][character]['palette']
            target = fixture['palettes'][index]['rgba']
            result = translate(image['resource'], bytearray(target))
            mapping = observations[f'{image["group"]}:{index}']
            assert result['indexMap'] == [[source, mapping[source]]
                                         for source, _ in image['sourceIndexCounts']]
            full_checks.append({'resource': image['resource'], 'mapId': map_id,
                                'character': character, 'palette': index,
                                'indexMap': result['indexMap'],
                                'mappedIndicesSha256': result['mappedIndicesSha256'],
                                'rgbaSha256': result['rgbaSha256']})

    cycle_palettes = {character: {row['palette'] for row in contexts
                                 if row['mapId'] == 'acient' and row['character'] == character}
                      for character in range(62)}
    results, differences = [], []
    for image in images:
        resource, group = image['resource'], image['group']
        source_colors = groups[group]['rgba']
        direct_total = key_total = cycle_total = corrected_total = maximum_source = 0
        destinations = set()
        for context in contexts:
            index = context['palette']
            target = fixture['palettes'][index]['rgba']
            mapping = observations[f'{group}:{index}']
            counts = image['sourceIndexCounts']
            direct = sum(count for source, count in counts if mapping[source] != 1
                         and target[source * 4:source * 4 + 3]
                         != target[mapping[source] * 4:mapping[source] * 4 + 3])
            key = sum(count for source, count in counts if (source == 1) != (mapping[source] == 1))
            direct_total += direct
            key_total += key
            maximum_source = max(maximum_source, sum(count for source, count in counts
                if mapping[source] != 1 and source_colors[source * 4:source * 4 + 3]
                != target[mapping[source] * 4:mapping[source] * 4 + 3]))
            destinations.update(mapping[source] for source, _ in counts if source != mapping[source])
            if direct or key:
                differences.append({'resource': resource, 'context': contexts.index(context),
                                    'directSharedVsGdiPixels': direct, 'keyChangedPixels': key})
            displays = (cycle_palettes[context['character']] if context['mapId'] == 'acient'
                        else {index})
            for display_id in displays:
                display = fixture['palettes'][display_id]['rgba']
                for source, count in counts:
                    if mapping[source] == 1:
                        continue
                    original_rgb = display[mapping[source] * 4:mapping[source] * 4 + 3]
                    if context['mapId'] == 'acient' and display[source * 4:source * 4 + 3] != original_rgb:
                        cycle_total += count
                    corrected = 0 if resource in CORRECTED and source == 221 else source
                    if display[corrected * 4:corrected * 4 + 3] != original_rgb:
                        corrected_total += count
        assert key_total == corrected_total == 0
        results.append({'resource': resource, 'directSharedVsGdiPixelsAcrossContexts': direct_total,
                        'keyChangedPixelsAcrossContexts': key_total,
                        'ancientRetainedGdiVsDirectPixelsAcrossCyclePairs': cycle_total,
                        'correctedResidualPixelsAcrossContextsAndCyclePairs': corrected_total,
                        'sourceVsOriginalSharedPixelsPerImageMax': maximum_source,
                        'aliasDestinations': sorted(destinations)})
    assert len(contexts) == 1798 and len(palette_ids) == 560
    assert len(observations) == 1120 and len(full_checks) == 369
    return {
        'formatVersion': 1, 'sourceSha256': SOURCE_SHA256, 'platform': platform.platform(),
        'method': __doc__, 'helperSha256': digest(HELPER.read_bytes()),
        'mapPaletteFixtureSha256': digest(MAP_FIXTURE.read_bytes()), 'sourceEvidence': evidence,
        'counts': {'readyContexts': 496, 'ancientCycleContexts': 1302,
                   'uniquePalettes': 560, 'gdiStripObservations': 1120,
                   'fullImageCrossChecks': 360, 'additionalAffectedImageChecks': 9},
        'sourcePalettes': groups,
        'targetPalettes': [{'sourceFixtureIndex': index, 'sha256': fixture['palettes'][index]['sha256']}
                           for index in palette_ids],
        'images': images, 'contexts': contexts, 'observations': observations,
        'fullImageCrossChecks': full_checks, 'results': results, 'differences': differences,
        'requiredVisibleRemap': {'resources': sorted(CORRECTED), 'source': 221, 'destination': 0,
                                'sourcePixelsPerImage': 651,
                                'affectedCharacters': [10, 15, 16, 21, 33, 34, 39, 42, 43, 56, 57, 59]},
        'limits': [
            'The fixed baseline uses modern Windows offscreen GDI, not an original Win9x display.',
            'All map/character palette combinations are characterized; this does not prove gameplay reaches every combination.',
            'Ancient contexts include the independently recorded rotation and native type-1 cases over indices 155..161.',
            'Complete numeric construction maps remain in the fixture; only the three source221-to0 changes affect visible pixels during these overlay lifetimes.',
            'Actor/portrait aliases can change after a later actor replacement, but these temporary overlays are already destroyed then.',
            'No original executable process, GUI, display-mode change, product renderer, or gameplay RNG is used.',
        ],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true', help='Re-observe and compare without writing the fixture')
    args = parser.parse_args()
    result = observe()
    if args.check:
        if json.loads(OUTPUT.read_text(encoding='utf8')) != result:
            raise SystemExit('Original map overlay GDI fixture differs; regenerate and review.')
    else:
        # Dense numeric vectors remain complete; compact JSON avoids expanding
        # 286,720 destination bytes to over a million whitespace-only lines.
        OUTPUT.write_text(json.dumps(result, separators=(',', ':')) + '\n', encoding='utf8')
    print(json.dumps({'verified': args.check, **result['counts'],
                      'requiredVisibleRemap': result['requiredVisibleRemap']}))


if __name__ == '__main__':
    main()
