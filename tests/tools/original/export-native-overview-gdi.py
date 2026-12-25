"""Observe the original overview's BMP-to-shared-palette GDI translations.

Uses the same offscreen LoadImageA(0x2010) / StretchBlt baseline as the other
native UI exporters. It does not start the game or change the display mode.
Normal builds consume the saved catalog; --check repeats the observations.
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
# Load only the shared observation helpers, before either UI export entrypoint.
scope = {'__file__': str(HELPER), '__name__': 'overview_gdi_helpers'}
exec(compile(HELPER.read_text(encoding='utf8').split("if '--shell' in sys.argv:")[0], str(HELPER), 'exec'), scope)
palette, translate, original_path = (scope[k] for k in ('palette', 'translate', 'path'))
manifest, rules = scope['manifest'], scope['rules']
digest = lambda value: hashlib.sha256(value).hexdigest()
source_hash = digest((ROOT / 'research/original/N2Game.exe').read_bytes())
assert source_hash == scope['native']['sourceSha256']
sampling_path = ROOT / 'tests/fixtures/original-overview-sampling.json'
sampling = json.loads(sampling_path.read_text(encoding='utf8'))


def resolve(name):
    name = name.replace('\\', '/').lower()
    return next(v for v in [name, 'install/' + name, 'cd/data/' + name, 'cd/' + name]
                if v in manifest['resources'])


def read(resource):
    data = original_path(resource).read_bytes()
    assert digest(data) == manifest['resources'][resource]['sha256'], resource
    return data


def image(resource):
    data = read(resource)
    width, height = struct.unpack_from('<ii', data, 18)
    assert (width, height) == (640, 480)
    assert struct.unpack_from('<HI', data, 28) == (8, 0)
    pitch = (width + 3) & ~3
    start = struct.unpack_from('<I', data, 10)[0]
    return b''.join(data[start + y * pitch:start + y * pitch + width]
                    for y in reversed(range(height)))


characters = []
for character, directory in enumerate(rules['characters']['directories']):
    model = directory.rstrip('/').split('/')[-1]
    actor = resolve(directory + rules['characters']['animationSuffixes'][0].replace('M00', model))
    face = resolve(rules['characters']['portraits'][character])
    read(actor)
    read(face)
    characters.append({'actor': actor, 'face': face})

palettes, palette_ids = [], {}
observations, observation_ids = [], {}
index_maps, index_map_ids = [], {}
source_palettes, strips = {}, {}
tiles, maps, visible = {}, {}, []


def palette_id(colors):
    key = digest(colors)
    if key not in palette_ids:
        palette_ids[key] = len(palettes)
        palettes.append({'sha256': key, 'rgba': list(colors)})
    return palette_ids[key]


def observe(source, colors):
    target = palette_id(colors)
    key = (source, target)
    if key not in observation_ids:
        result = translate(source, colors)
        observation_ids[key] = len(observations)
        observations.append({'sourcePalette': source, 'targetPalette': target,
                             'indexMap': result['indexMap'],
                             'mappedIndicesSha256': result['mappedIndicesSha256']})
    return observation_ids[key]


def sparse_map(mapping, colors, used):
    # Equal-RGB aliases do not need runtime entries. All overview tiles are
    # opaque, and the shared palette stays fixed while the overview is open.
    result = [[i, mapping[i]] for i in sorted(used)
              if colors[i * 4:i * 4 + 3] != colors[mapping[i] * 4:mapping[i] * 4 + 3]]
    key = tuple(tuple(pair) for pair in result)
    if key not in index_map_ids:
        index_map_ids[key] = len(index_maps)
        index_maps.append(result)
    return index_map_ids[key]


def target_palette(terrain, character):
    colors = palette('install/bmp/empty.bmp')
    parts = [(terrain, 2, 161), (character['actor'], 162, 201),
             (character['face'], 202, 221), ('install/bmp/pm06a010.bmp', 222, 254)]
    for resource, first, last in parts:
        colors[first * 4:(last + 1) * 4] = palette(resource)[first * 4:(last + 1) * 4]
    return colors


with tempfile.TemporaryDirectory(prefix='virtual-life-overview-gdi-') as temporary:
    temp = Path(temporary).resolve()

    def path(resource):
        return strips[resource] if resource in strips else original_path(resource)

    scope['path'] = path

    def strip(resource):
        colors = palette(resource)
        key = digest(colors)
        if key not in strips:
            header = struct.pack('<2sIHHI', b'BM', 1334, 0, 0, 1078)
            info = struct.pack('<IiiHHIIiiII', 40, 256, 1, 1, 8, 0, 256, 0, 0, 256, 0)
            bgr = bytes(v for i in range(256)
                        for v in [colors[i * 4 + 2], colors[i * 4 + 1], colors[i * 4], 0])
            data = header + info + bgr + bytes(range(256))
            strips[key] = temp / (key + '.bmp')
            strips[key].write_bytes(data)
            source_palettes[key] = {'rgba': list(colors), 'stripSha256': digest(data)}
        return key

    for meta in rules['mapOverview']['maps']:
        map_id = meta['mapId']
        if map_id in maps:
            assert maps[map_id]['dimensions'] == [meta['tileWidth'], meta['tileHeight']]
            assert maps[map_id]['tiles'] == [t['resource'] for t in meta['tiles']]
            continue
        terrain = meta['tiles'][0]['resource']
        original = palette(terrain)
        source = strip(terrain)
        axes = next(c for c in sampling['cases']
                    if c['destination'] == [meta['tileWidth'], meta['tileHeight']]
                    and c['destinationOrigin'] == [0, 0])
        used = set()
        for tile in meta['tiles']:
            resource = tile['resource']
            assert strip(resource) == source, 'Overview tiles have different source palettes'
            pixels = image(resource)
            counts = collections.Counter(pixels)
            sampled = collections.Counter(pixels[y * 640 + x]
                                          for y in axes['sourceY'] for x in axes['sourceX'])
            used.update(counts)
            tiles[resource] = {'sha256': manifest['resources'][resource]['sha256'],
                               'indices': [list(pair) for pair in sorted(counts.items())],
                               'sampledIndices': [list(pair) for pair in sorted(sampled.items())]}
        contexts = []
        for character, actor in enumerate(characters):
            colors = target_palette(terrain, actor)
            observation = observe(source, colors)
            mapping = dict(observations[observation]['indexMap'])
            contexts.append({'palette': palette_id(colors), 'observation': observation,
                             'indexMap': sparse_map(mapping, colors, used)})
            changed = []
            for tile in meta['tiles']:
                rows = [{'sourceIndex': i, 'mappedIndex': mapping[i], 'count': count,
                         'previousRgb': list(original[i * 4:i * 4 + 3]),
                         'mappedRgb': list(colors[mapping[i] * 4:mapping[i] * 4 + 3])}
                        for i, count in tiles[tile['resource']]['sampledIndices']
                        if original[i * 4:i * 4 + 3] != colors[mapping[i] * 4:mapping[i] * 4 + 3]]
                if rows:
                    changed.append({'resource': tile['resource'], 'changes': rows})
            visible.append({'mapId': map_id, 'character': character,
                            'changedPixels': sum(r['count'] for t in changed for r in t['changes']),
                            'tiles': changed})
        maps[map_id] = {'terrain': terrain, 'sourcePalette': source,
                        'dimensions': [meta['tileWidth'], meta['tileHeight']],
                        'tiles': [t['resource'] for t in meta['tiles']], 'characters': contexts}
        print(json.dumps({'mapId': map_id, 'gdiObservations': len(observations)}), flush=True)

    # Check the palette-strip optimization against real, full-size source
    # images, including all three maps with nonstandard source index 1.
    checks = {(map_id, 0, row['terrain']) for map_id, row in maps.items()}
    for map_id in ['park', 'study', 'play']:
        rare = next(resource for resource in maps[map_id]['tiles']
                    if dict(tiles[resource]['indices']).get(1, 0))
        checks.add((map_id, 0, rare))
    checks.update({('park', 0, 'install/map/park/park.m12'),
                   ('park', 35, 'install/map/park/park.m12'),
                   ('play', 6, 'install/map/play/play.m12'),
                   ('play', 37, 'install/map/play/play.m13')})
    full_checks = []
    for map_id, character, resource in sorted(checks):
        context = maps[map_id]['characters'][character]
        colors = bytearray(palettes[context['palette']]['rgba'])
        full = translate(resource, colors)
        observed = dict(observations[context['observation']]['indexMap'])
        assert all(observed[a] == b for a, b in full['indexMap']), resource
        full_checks.append({'mapId': map_id, 'character': character, 'resource': resource,
                            'mappedIndicesSha256': full['mappedIndicesSha256'],
                            'indexMap': full['indexMap']})

    # Ancient-map cycling is paused inside the overview. Opening it can
    # inherit any prior cycle state. Check all 3x4 rotations and all reachable
    # type-1 duplicate-color states, rather than assuming numeric identity.
    ancient = maps['acient']
    used = set(i for resource in ancient['tiles'] for i, _ in tiles[resource]['indices'])
    original = palette(ancient['terrain'])
    variants = []
    for first in range(3):
        band = [155, 156, 157]
        rotated = band[-first:] + band[:-first] if first else band
        for second in range(4):
            band = [158, 159, 160, 161]
            other = band[-second:] + band[:-second] if second else band
            variants.append(('rotation', first, second, rotated + other))
        for second, other in enumerate([[158, 159, 160, 161], [158, 158, 160, 161],
                                        [158, 158, 158, 161]]):
            variants.append(('nativeType1', first, second, rotated + other))
    cycle_contexts = []
    for character, actor in enumerate(characters):
        base = target_palette(ancient['terrain'], actor)
        for kind, first, second, mapping in variants:
            colors = bytearray(base)
            for i, source_index in enumerate(mapping, 155):
                colors[i * 4:i * 4 + 4] = base[source_index * 4:source_index * 4 + 4]
            observation = observe(ancient['sourcePalette'], colors)
            observed = dict(observations[observation]['indexMap'])
            assert all(original[i * 4:i * 4 + 3] == colors[observed[i] * 4:observed[i] * 4 + 3]
                       for i in used), (character, kind, first, second)
            cycle_contexts.append({'character': character, 'kind': kind,
                                   'first': first, 'second': second,
                                   'palette': palette_id(colors), 'observation': observation})

catalog = {'formatVersion': 1, 'sourceSha256': source_hash, 'characters': characters,
           'maps': {key: [c['indexMap'] for c in row['characters']] for key, row in maps.items()},
           'indexMaps': index_maps}
fixture = {
    'formatVersion': 1, 'sourceSha256': source_hash,
    'helperSha256': digest(HELPER.read_bytes()), 'platform': platform.platform(),
    'samplingFixtureSha256': digest(sampling_path.read_bytes()),
    'method': 'Actual offscreen LoadImageA(0x2010) and equal-size StretchBlt(SRCCOPY) '
              'into 8-bit shared-palette DIBs. Full source images cross-check the 256-index '
              'palette strips. Modern Windows GDI baseline; no original game process, '
              'window, display-mode change, or Win9x capture.',
    'evidence': ['0x00402800', '0x00401207', '0x0040121e', '0x004083e9',
                 '0x004589c0', '0x0045cf40', '0x0045d150'],
    'paletteSections': {'base': 'install/bmp/empty.bmp', 'terrain': [2, 161],
                        'canonicalActor': [162, 201], 'portrait': [202, 221],
                        'hud': [222, 254]},
    'characters': characters, 'sourcePalettes': source_palettes, 'palettes': palettes,
    'observations': observations, 'tiles': tiles, 'maps': maps,
    'fullImageCrossChecks': full_checks, 'visibleChanges': visible,
    'ancientCycles': {'sourceRgbInvariant': True, 'usedCycleIndices': sorted(used & set(range(155, 162))),
                      'contexts': cycle_contexts},
}
destinations = [(ROOT / 'tests/fixtures/original-native-overview-gdi.json', fixture),
                (ROOT / 'framework/data/catalog/native-overview-gdi.json', catalog)]
for destination, value in destinations:
    if '--check' in sys.argv:
        assert json.loads(destination.read_text(encoding='utf8')) == value, destination
    else:
        destination.write_text(json.dumps(value, ensure_ascii=False, separators=(',', ':')) + '\n', encoding='utf8')
print(json.dumps({'maps': len(maps), 'characters': len(characters), 'tiles': len(tiles),
                  'gdiObservations': len(observations), 'fullImageCrossChecks': len(full_checks),
                  'indexMaps': len(index_maps), 'cycleContexts': len(cycle_contexts),
                  'catalogBytes': destinations[1][0].stat().st_size}), flush=True)
