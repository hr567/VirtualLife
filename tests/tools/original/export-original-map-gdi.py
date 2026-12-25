"""Observe construction-time ordinary-map BMP translations, without game GUI.

The nine original terrain slots retain numeric destination indices across later
palette changes. Equal-RGB aliases therefore remain in this catalog. This is
the established modern Windows offscreen GDI baseline, not a Win9x capture.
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
scope = {'__file__': str(HELPER), '__name__': 'ordinary_map_gdi_helpers'}
exec(compile(HELPER.read_text(encoding='utf8').split("if '--shell' in sys.argv:")[0], str(HELPER), 'exec'), scope)
palette, translate, original_path = (scope[key] for key in ('palette', 'translate', 'path'))
manifest, rules = scope['manifest'], scope['rules']
map_definitions = json.loads((ROOT / 'framework/data/catalog/maps.json').read_text(encoding='utf8'))['maps']
digest = lambda data: hashlib.sha256(data).hexdigest()
exe = (ROOT / 'research/original/N2Game.exe').read_bytes()
source_hash = digest(exe)
assert source_hash == scope['native']['sourceSha256']


def read(resource):
    data = original_path(resource).read_bytes()
    assert digest(data) == manifest['resources'][resource]['sha256'], resource
    return data


def resolve(resource):
    name = resource.replace('\\', '/').lower()
    return next(key for key in [name, 'install/' + name, 'cd/data/' + name, 'cd/' + name]
                if key in manifest['resources'])


def image(resource):
    data = read(resource)
    assert data[:2] == b'BM' and struct.unpack_from('<HI', data, 28) == (8, 0)
    width, height = struct.unpack_from('<ii', data, 18)
    assert width > 0 and height > 0
    pitch = (width + 3) & ~3
    start = struct.unpack_from('<I', data, 10)[0]
    pixels = b''.join(data[start + y * pitch:start + y * pitch + width]
                      for y in reversed(range(height)))
    return width, height, pixels


characters = []
for character, directory in enumerate(rules['characters']['directories']):
    model = directory.rstrip('/').split('/')[-1]
    actor = resolve(directory + rules['characters']['animationSuffixes'][0].replace('M00', model))
    face = resolve(rules['characters']['portraits'][character])
    read(actor)
    read(face)
    characters.append({'actor': actor, 'face': face})
assert len(characters) == 62

palettes, palette_ids = [], {}
observations, observation_ids = [], {}
index_maps, index_map_ids = [], {}
source_palettes, strips = {}, {}
maps, tiles, floaters = {}, {}, {}
full_checks = []


def translate_truecolor(resource, target):
    """Observe the sole 24-bit floater directly, retaining its 83 RGB keys."""
    c, w, gdi, user = (scope[key] for key in ['c', 'w', 'gdi', 'user'])
    raw = read(resource)
    assert raw[:2] == b'BM' and struct.unpack_from('<HI', raw, 28) == (24, 0)
    width, height = struct.unpack_from('<ii', raw, 18)
    assert width > 0 and height > 0
    source_pitch, pitch = (width * 3 + 3) & ~3, (width + 3) & ~3
    start = struct.unpack_from('<I', raw, 10)[0]
    original = [int.from_bytes(raw[start + y * source_pitch + x * 3:start + y * source_pitch + x * 3 + 3], 'little')
                for y in reversed(range(height)) for x in range(width)]
    source = user.LoadImageA(None, str(original_path(resource)).encode('mbcs'), 0, 0, 0, 0x2010)
    if not source:
        raise c.WinError(c.get_last_error())
    source_dc = gdi.CreateCompatibleDC(None)
    old_source = gdi.SelectObject(source_dc, source)
    bgr = bytes(v for i in range(256) for v in [target[i * 4 + 2], target[i * 4 + 1], target[i * 4], 0])
    info = c.create_string_buffer(struct.pack('<IiiHHIIiiII', 40, width, -height, 1, 8, 0, 0, 0, 0, 256, 0) + bgr)
    bits = c.c_void_p()
    destination = gdi.CreateDIBSection(None, info, 0, c.byref(bits), None, 0)
    if not destination:
        raise c.WinError(c.get_last_error())
    destination_dc = gdi.CreateCompatibleDC(None)
    old_destination = gdi.SelectObject(destination_dc, destination)
    try:
        if not gdi.StretchBlt(destination_dc, 0, 0, width, height, source_dc, 0, 0, width, height, 0xcc0020):
            raise c.WinError(c.get_last_error())
        gdi.GdiFlush()
        mapped = b''.join(c.string_at(bits.value + y * pitch, width) for y in range(height))
        mapping = {}
        for before, after in zip(original, mapped):
            assert before not in mapping or mapping[before] == after, 'RGB conversion is not deterministic'
            mapping[before] = after
        different = [i for i, (before, after) in enumerate(zip(original, mapped))
                     if [(before >> 16) & 255, (before >> 8) & 255, before & 255] != list(target[after * 4:after * 4 + 3])]
        return {'width': width, 'height': height, 'sourceFirstRgb': original[0], 'transparentIndex': mapped[0],
                'rgbMap': [list(pair) for pair in sorted(mapping.items())],
                'sourceRgbCounts': [list(pair) for pair in sorted(collections.Counter(original).items())],
                'mappedIndexCounts': [list(pair) for pair in sorted(collections.Counter(mapped).items())],
                'mappedIndicesSha256': digest(mapped), 'mappedIndicesHex': mapped.hex(),
                'constructionRgbDifferencePixels': len(different),
                'visibleConstructionRgbDifferencePixels': sum(mapped[i] != mapped[0] for i in different)}
    finally:
        gdi.SelectObject(destination_dc, old_destination)
        gdi.DeleteObject(destination)
        gdi.DeleteDC(destination_dc)
        gdi.SelectObject(source_dc, old_source)
        gdi.DeleteObject(source)
        gdi.DeleteDC(source_dc)


def palette_id(colors):
    key = digest(colors)
    if key not in palette_ids:
        palette_ids[key] = len(palettes)
        palettes.append({'sha256': key, 'rgba': list(colors)})
    return palette_ids[key]


def observe(source, colors):
    target = palette_id(colors)
    key = source, target
    if key not in observation_ids:
        result = translate(source, colors)
        assert [pair[0] for pair in result['indexMap']] == list(range(256))
        observation_ids[key] = len(observations)
        observations.append({'sourcePalette': source, 'targetPalette': target,
                             'indexMap': result['indexMap'],
                             'mappedIndicesSha256': result['mappedIndicesSha256']})
    return observation_ids[key]


def numeric_map(observation, used):
    # Keep numeric aliases even when their current RGB values happen to match.
    mapping = dict(observations[observation]['indexMap'])
    result = [[i, mapping[i]] for i in sorted(used) if i != mapping[i]]
    key = tuple(tuple(pair) for pair in result)
    if key not in index_map_ids:
        index_map_ids[key] = len(index_maps)
        index_maps.append(result)
    return index_map_ids[key]


def construction_palette(terrain, phase, character=0):
    colors = palette('install/bmp/empty.bmp')
    parts = [(terrain, 2, 161), ('install/bmp/time01.bmp', 222, 254)]
    if phase in ['nativeLoad', 'ready']:
        parts.append((characters[character]['actor'], 162, 201))
    if phase == 'ready':
        parts.extend([(characters[character]['face'], 202, 221), ('install/bmp/pm06a010.bmp', 222, 254)])
    for resource, first, last in parts:
        colors[first * 4:(last + 1) * 4] = palette(resource)[first * 4:(last + 1) * 4]
    return colors


def context(source, colors, used):
    observation = observe(source, colors)
    return {'palette': palette_id(colors), 'observation': observation,
            'indexMap': numeric_map(observation, used)}


def full_check(map_id, phase, character, resource, context):
    colors = bytearray(palettes[context['palette']]['rgba'])
    result = translate(resource, colors)
    expected = dict(observations[context['observation']]['indexMap'])
    assert all(expected[a] == b for a, b in result['indexMap']), (resource, phase, character)
    full_checks.append({'mapId': map_id, 'phase': phase, 'character': character,
                        'resource': resource, 'pixels': result['width'] * result['height'],
                        'mappedIndicesSha256': result['mappedIndicesSha256'],
                        'indexMap': result['indexMap']})


with tempfile.TemporaryDirectory(prefix='map-gdi-', dir=ROOT / 'output') as temporary:
    temp = Path(temporary).resolve()
    assert temp.parent == (ROOT / 'output').resolve()
    scope['path'] = lambda resource: strips[resource] if resource in strips else original_path(resource)

    def strip(resource):
        colors = palette(resource)
        key = digest(colors)
        if key not in strips:
            bgr = bytes(v for i in range(256)
                        for v in [colors[i * 4 + 2], colors[i * 4 + 1], colors[i * 4], 0])
            data = (struct.pack('<2sIHHI', b'BM', 1334, 0, 0, 1078)
                    + struct.pack('<IiiHHIIiiII', 40, 256, 1, 1, 8, 0, 256, 0, 0, 256, 0)
                    + bgr + bytes(range(256)))
            strips[key] = temp / (key + '.bmp')
            strips[key].write_bytes(data)
            source_palettes[key] = {'rgba': list(colors), 'stripSha256': digest(data)}
        return key

    for definition in map_definitions:
        map_id = definition['id']
        terrain = definition['backgroundTiles'][0]['resourceId']
        source = strip(terrain)
        used, total = set(), collections.Counter()
        resources = [tile['resourceId'] for tile in definition['backgroundTiles']]
        for resource in resources:
            assert strip(resource) == source, 'A map contains different terrain palettes'
            width, height, pixels = image(resource)
            assert (width, height) == (640, 480)
            counts = collections.Counter(pixels)
            used.update(counts)
            total.update(counts)
            tiles[resource] = {'sha256': manifest['resources'][resource]['sha256'],
                               'indices': [list(pair) for pair in sorted(counts.items())]}
        contexts = {'initial': context(source, construction_palette(terrain, 'initial'), used)}
        for phase in ['nativeLoad', 'ready']:
            contexts[phase] = [context(source, construction_palette(terrain, phase, character), used)
                               for character in range(62)]
        maps[map_id] = {'terrain': terrain, 'sourcePalette': source, 'tiles': resources,
                        'usedIndices': sorted(used), 'counts': [list(pair) for pair in sorted(total.items())],
                        **contexts}
        # Initial and both post-actor phases each get a whole-image check.
        for phase in ['initial', 'nativeLoad', 'ready']:
            row = contexts[phase] if phase == 'initial' else contexts[phase][0]
            full_check(map_id, phase, 0, terrain, row)
        # Each distinct numeric translation is additionally checked on the
        # actual tile with the most source indices affected by that mapping.
        seen = set()
        for phase in ['initial', 'nativeLoad', 'ready']:
            rows = [contexts[phase]] if phase == 'initial' else contexts[phase]
            for character, row in enumerate(rows):
                if row['indexMap'] in seen:
                    continue
                seen.add(row['indexMap'])
                changed = {a for a, _ in index_maps[row['indexMap']]}
                resource = max(resources, key=lambda resource: sum(n for i, n in tiles[resource]['indices'] if i in changed))
                full_check(map_id, phase, character, resource, row)
        # Original 417C82 installs terrain; 417C8D then constructs floater BMPs
        # with mode 2 and derives their key from the converted top-left pixel.
        directory = definition['sourceResource'].rsplit('/', 1)[0]
        for name, fields in definition['legacySections'].items():
            if not name.startswith('Floater_'):
                continue
            resource = resolve(directory + '/' + fields['File'])
            if resource in floaters:
                continue
            if struct.unpack_from('<H', read(resource), 28)[0] == 24:
                colors = construction_palette(terrain, 'initial')
                result = translate_truecolor(resource, colors)
                floaters[resource] = {'mapId': map_id, 'sha256': manifest['resources'][resource]['sha256'],
                                      'palette': palette_id(colors), **result}
                full_checks.append({'mapId': map_id, 'phase': 'floaterInitial', 'character': 0,
                                    'resource': resource, 'pixels': result['width'] * result['height'],
                                    'mappedIndicesSha256': result['mappedIndicesSha256'], 'rgbMap': result['rgbMap']})
                continue
            _, _, pixels = image(resource)
            colors = construction_palette(terrain, 'initial')
            counts = collections.Counter(pixels)
            row = context(strip(resource), colors, counts)
            converted_key = dict(observations[row['observation']]['indexMap'])[pixels[0]]
            floaters[resource] = {'mapId': map_id, 'sha256': manifest['resources'][resource]['sha256'],
                                  'sourcePalette': strip(resource), 'indices': [list(pair) for pair in sorted(counts.items())],
                                  'sourceFirstPixel': pixels[0], 'transparentIndex': converted_key, **row}
            full_check(map_id, 'floaterInitial', 0, resource, row)
        print(json.dumps({'mapId': map_id, 'observations': len(observations),
                          'numericMaps': len(index_maps), 'floaters': len(floaters)}), flush=True)

    # Both native type-1 states and the stronger arbitrary rotation baseline
    # are observed; only the three entries actually used by terrain may be
    # projected into the runtime lookup after exact numeric invariance checks.
    ancient = maps['acient']
    variants = []
    for first in range(3):
        band = [155, 156, 157]
        rotated = band[-first:] + band[:-first] if first else band
        for second in range(4):
            band = [158, 159, 160, 161]
            other = band[-second:] + band[:-second] if second else band
            variants.append(('rotation', first, second, rotated + other))
        for second, other in enumerate([[158, 159, 160, 161], [158, 158, 160, 161], [158, 158, 158, 161]]):
            variants.append(('nativeType1', first, second, rotated + other))
    cycle_contexts, cycle_lookup = [], {}
    for character in range(62):
        base = construction_palette(ancient['terrain'], 'ready', character)
        for kind, first, second, mapping in variants:
            colors = bytearray(base)
            for i, source_index in enumerate(mapping, 155):
                colors[i * 4:i * 4 + 4] = base[source_index * 4:source_index * 4 + 4]
            row = context(ancient['sourcePalette'], colors, ancient['usedIndices'])
            key = tuple(mapping[:3])
            assert key not in cycle_lookup or cycle_lookup[key] == row['indexMap']
            cycle_lookup[key] = row['indexMap']
            cycle_contexts.append({'character': character, 'kind': kind, 'first': first,
                                   'second': second, 'sourceIndices': mapping, **row})
    for source_indices, map_index in cycle_lookup.items():
        row = next(row for row in cycle_contexts if row['indexMap'] == map_index)
        resource = max(ancient['tiles'], key=lambda resource: sum(n for i, n in tiles[resource]['indices'] if 155 <= i <= 157))
        full_check('acient', 'cycle-' + '-'.join(map(str, source_indices)), row['character'], resource, row)

# Historical mappings displayed under each later character palette. Store
# grouped construction contexts rather than duplicating 62x62 identical rows.
history = {}
for map_id, row in maps.items():
    constructions = collections.defaultdict(list)
    constructions[row['initial']['indexMap']].append({'phase': 'initial'})
    for phase in ['nativeLoad', 'ready']:
        for character, context_row in enumerate(row[phase]):
            constructions[context_row['indexMap']].append({'phase': phase, 'character': character})
    if map_id == 'acient':
        for source_indices, map_index in cycle_lookup.items():
            constructions[map_index].append({'phase': 'cycle', 'sourceIndices': list(source_indices)})
    original = palette(row['terrain'])
    groups = []
    for map_index, origins in constructions.items():
        mapping = dict(index_maps[map_index])
        displays = []
        for character, current in enumerate(row['ready']):
            colors = palettes[current['palette']]['rgba']
            current_mapping = dict(index_maps[current['indexMap']])
            changes, retained = [], []
            for source_index, count in row['counts']:
                destination = mapping.get(source_index, source_index)
                now = current_mapping.get(source_index, source_index)
                rgb = colors[destination * 4:destination * 4 + 3]
                if list(original[source_index * 4:source_index * 4 + 3]) != rgb:
                    changes.append({'source': source_index, 'destination': destination, 'pixels': count,
                                    'sourceRgb': list(original[source_index * 4:source_index * 4 + 3]), 'displayRgb': rgb})
                if rgb != colors[now * 4:now * 4 + 3]:
                    retained.append({'source': source_index, 'retainedDestination': destination,
                                     'reconstructedDestination': now, 'pixels': count})
            displays.append({'character': character, 'sourceRgbChanges': changes,
                             'historyVersusReconstruction': retained})
        groups.append({'indexMap': map_index, 'constructionContexts': origins, 'finalDisplays': displays})
    history[map_id] = groups

pe = struct.unpack_from('<I', exe, 60)[0]
section = pe + 24 + struct.unpack_from('<H', exe, pe + 20)[0]
base = struct.unpack_from('<I', exe, pe + 52)[0]


def code(address, size):
    rva = address - base
    for i in range(struct.unpack_from('<H', exe, pe + 6)[0]):
        at = section + i * 40
        start = struct.unpack_from('<I', exe, at + 12)[0]
        length = struct.unpack_from('<I', exe, at + 16)[0]
        if start <= rva and rva + size <= start + length:
            offset = struct.unpack_from('<I', exe, at + 20)[0] + rva - start
            return {'address': f'0x{address:08x}', 'bytes': exe[offset:offset + size].hex()}
    raise ValueError('Unmapped original source instruction')


catalog = {'formatVersion': 1, 'sourceSha256': source_hash, 'characters': characters,
           'maps': {key: {'initial': row['initial']['indexMap'],
                          **{phase: [v['indexMap'] for v in row[phase]] for phase in ['nativeLoad', 'ready']}}
                    for key, row in maps.items()},
           'ancientCycles': [{'sourceIndices': list(key), 'indexMap': value} for key, value in cycle_lookup.items()],
           'floaters': {key: {**({'rgbMap': row['rgbMap']} if 'rgbMap' in row else {'indexMap': row['indexMap']}),
                             'transparentIndex': row['transparentIndex']}
                        for key, row in floaters.items()}, 'indexMaps': index_maps}
fixture = {
    'formatVersion': 1, 'sourceSha256': source_hash, 'helperSha256': digest(HELPER.read_bytes()),
    'platform': platform.platform(),
    'method': 'Actual offscreen LoadImageA(0x2010) and equal-size StretchBlt(SRCCOPY) into 8-bit DIBs; '
              'numeric destination indices retained across later palette changes. Palette strips cross-checked '
              'against complete original images. Modern Windows GDI baseline; no original GUI, display-mode change, '
              'or Win9x capture.',
    'palettePhases': {'base': 'install/bmp/empty.bmp', 'terrain': [2, 161], 'initialHud': 'install/bmp/time01.bmp',
                      'canonicalActor': [162, 201], 'portrait': [202, 221], 'readyHud': 'install/bmp/pm06a010.bmp',
                      'hudRange': [222, 254], 'initial': ['terrain', 'initialHud'],
                      'nativeLoad': ['terrain', 'initialHud', 'canonicalActor'],
                      'ready': ['terrain', 'canonicalActor', 'portrait', 'readyHud']},
    'sourceInstructions': [code(address, size) for address, size in [
        (0x413e4d, 73), (0x417c5e, 64), (0x417d60, 296), (0x401207, 28),
        (0x40f45d, 530), (0x40fef0, 39), (0x4149df, 215),
        (0x419a98, 50), (0x419cb2, 20), (0x45b0f0, 465),
        (0x45cf40, 46), (0x45d150, 265), (0x41737a, 100)]],
    'characters': characters, 'sourcePalettes': source_palettes, 'palettes': palettes,
    'observations': observations, 'maps': maps, 'tiles': tiles, 'floaters': floaters,
    'ancientCycles': {'usedCycleIndices': sorted(set(ancient['usedIndices']) & set(range(155, 162))),
                      'contexts': cycle_contexts, 'runtimeNumericMappings': len(cycle_lookup)},
    'historyComparisons': history, 'fullImageCrossChecks': full_checks,
}
destinations = [(ROOT / 'tests/fixtures/original-map-gdi.json', fixture),
                (ROOT / 'framework/data/catalog/native-map-gdi.json', catalog)]
for destination, value in destinations:
    if '--check' in sys.argv:
        assert json.loads(destination.read_text(encoding='utf8')) == value, destination
    else:
        destination.write_text(json.dumps(value, ensure_ascii=False, separators=(',', ':')) + '\n', encoding='utf8')
print(json.dumps({'maps': len(maps), 'characters': len(characters), 'tiles': len(tiles), 'floaters': len(floaters),
                  'gdiObservations': len(observations), 'fullImageCrossChecks': len(full_checks),
                  'checkedPixels': sum(row['pixels'] for row in full_checks), 'indexMaps': len(index_maps),
                  'cycleContexts': len(cycle_contexts), 'catalogBytes': destinations[1][0].stat().st_size}), flush=True)
