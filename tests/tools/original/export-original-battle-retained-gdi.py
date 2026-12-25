"""Observe retained ordinary-battle BMP construction indices with Windows GDI.

--cases-only publishes two controlled BG3 contexts first. The full run covers
9 backgrounds x 2 sexes x 31 actor classes x 15 enemies. Source and complete
target palettes are deduplicated by bytes, never by nearest-color guesses.
Only a background's own bitmap/overlay is constructed in that context.
No original process, GUI, display-mode change, or product renderer is used.
"""

import argparse
import collections
import ctypes as c
from ctypes import wintypes as w
import hashlib
import importlib.util
import json
import platform
import struct
import sys
import tempfile
import time
from functools import lru_cache
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[3]
OUTPUT = ROOT / 'tests/fixtures/original-battle-retained-gdi.json'
HELPER = ROOT / 'tests/tools/original/export-native-ui-gdi.py'
PALETTE_TOOL = ROOT / 'tests/tools/original/export-original-battle-portraits-gdi.py'
SOURCE = ROOT / 'research/original/N2Game.exe'
SOURCE_SHA256 = 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0'
GROUPS = ['cards', 'selectedCards', 'panels', 'words', 'cross', 'healthBar',
          'hpDigits', 'attackButton', 'timeDigits', 'backgrounds', 'backgroundOverlays']
CASES = ['3:0:27:0', '3:1:27:0']
PUBLIC_CONTEXT = '3:1:30:1'
digest = lambda data: hashlib.sha256(data).hexdigest()


def load_definitions():
    scope = {'__file__': str(HELPER), '__name__': 'retained_gdi_helpers'}
    definitions = HELPER.read_text(encoding='utf8').split("if '--shell' in sys.argv:", 1)[0]
    exec(compile(definitions, str(HELPER), 'exec'), scope)
    spec = importlib.util.spec_from_file_location('retained_palette_evidence', PALETTE_TOOL)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    selection, evidence = module.original_evidence(SOURCE.read_bytes(), scope['manifest'])
    return scope, selection, evidence


def retained_evidence(raw, manifest, selection, evidence):
    pe = struct.unpack_from('<I', raw, 0x3c)[0]
    optional = pe + 24
    base = struct.unpack_from('<I', raw, optional + 28)[0]
    section = optional + struct.unpack_from('<H', raw, pe + 20)[0]

    def code(address, length):
        rva = address - base
        for i in range(struct.unpack_from('<H', raw, pe + 6)[0]):
            at = section + i * 40
            start, size, offset = struct.unpack_from('<III', raw, at + 12)
            if start <= rva and rva + length <= start + size:
                return raw[offset + rva - start:offset + rva - start + length]
        raise ValueError(f'Unmapped original address {address:08X}')

    def name(address):
        value = code(address, 128).split(b'\0', 1)[0].decode('gbk').replace('\\', '/').lower().lstrip('./')
        while '//' in value:
            value = value.replace('//', '/')
        return next(v for v in [value, 'install/' + value, 'cd/data/' + value, 'cd/' + value]
                    if v in manifest['resources'])

    def pointer(address):
        return name(struct.unpack('<I', code(address, 4))[0])

    selection.update({
        'cards': [pointer(0x48003c + i * 4) for i in range(15)],
        'selectedCards': [pointer(0x480078 + i * 4) for i in range(15)],
        'panels': [name(0x4800c0 + i * 40) for i in range(8)],
        'words': [pointer(0x483180 + i * 4) for i in range(16)],
        'cross': [pointer(0x4831c0)], 'healthBar': [pointer(0x4831e0)],
        'hpDigits': [pointer(0x482fa8 + i * 4) for i in range(10)],
        'attackButton': [name(0x48b1a0)], 'timeDigits': [name(0x48b190)],
        'backgroundOverlays': [pointer(0x48021c + i * 4) for i in range(5)],
    })
    calls = [
        ('background mode-0 construction', 0x433829, 0x458830),
        ('overlay mode-0 construction', 0x433884, 0x458830),
        ('overlay destination key 1', 0x43389d, 0x458b20),
        ('panel mode-0 construction', 0x4338dd, 0x458830),
        ('panel destination key 1', 0x4338f7, 0x458b20),
        ('cross mode-0 construction', 0x42f445, 0x458830),
        ('cross destination key 1', 0x42f462, 0x458b20),
        ('word mode-0 construction', 0x42f4e3, 0x458830),
        ('word read converted pixel 0,0', 0x42f507, 0x458d90),
        ('word destination key from converted pixel', 0x42f513, 0x458b20),
        ('health marker mode-0 construction', 0x42f558, 0x458830),
        ('health marker destination key 1', 0x42f56e, 0x458b20),
        ('HP digit mode-0 construction', 0x42f5aa, 0x458830),
        ('card mode-2 construction', 0x42f90e, 0x458830),
        ('card destination key 1', 0x42f928, 0x458b20),
        ('selected card mode-2 construction', 0x42f958, 0x458830),
        ('selected card destination key 1', 0x42f96f, 0x458b20),
        ('attack button wrapper', 0x42f49b, 0x459eb0),
        ('attack button mode-2 inner construction', 0x45a02c, 0x458830),
        ('time digit wrapper', 0x42f9ac, 0x45a7d0),
        ('time digit mode-2 inner construction', 0x45a892, 0x458830),
        ('time digit destination key 1', 0x42f9c7, 0x458b20),
    ]
    for label, address, target in calls:
        data = code(address, 5)
        assert data[0] == 0xe8 and address + 5 + struct.unpack_from('<i', data, 1)[0] == target, label
        evidence['calls'].append({'label': label, 'address': f'{address:08X}',
                                  'target': f'{target:08X}', 'bytes': data.hex()})
    evidence['retainedModeInstructions'] = []
    for address, expected, label in [
        (0x433817, '53', 'background pushes zero EBX'), (0x433872, '53', 'overlay pushes zero EBX'),
        (0x4338d8, '53', 'panels push zero EBX'), (0x42f43f, '6a00', 'cross mode 0'),
        (0x42f4dd, '6a00', 'words mode 0'), (0x42f552, '6a00', 'health marker mode 0'),
        (0x42f5a4, '6a00', 'HP digits mode 0'), (0x42f908, '6a02', 'cards mode 2'),
        (0x42f952, '6a02', 'selected cards mode 2'), (0x45a026, '6a02', 'attack button mode 2'),
        (0x45a88c, '6a02', 'time digits mode 2')]:
        assert code(address, len(bytes.fromhex(expected))).hex() == expected, label
        evidence['retainedModeInstructions'].append({'label': label, 'address': f'{address:08X}', 'bytes': expected})
    evidence['retainedInterpretation'] = [
        'Background/overlay/panels are constructed after all five main palette bands and before the intro; the other retained BMPs are constructed after intro under the same palette.',
        'Allocation mode 0 versus 2 changes surface capabilities; both use the same LoadImageA(0x2010) -> StretchBlt conversion path.',
        'Backgrounds are opaque. Numeric destination key 1 applies to all other retained BMPs except words.',
        'Words read destination GetPixel(0,0) after construction, then use that converted index as their key.',
        'Later effect palettes replace only indices 62..101 without recreating retained BMP surfaces.',
    ]
    return selection, evidence


class StripGdi:
    """Keep immutable source DCs; use a fresh target DIB for each palette.

    Every strip contains all 256 indices. No SetDIBColorTable mutation or
    inferred nearest-color calculation substitutes for an actual StretchBlt.
    """
    def __init__(self, scope, sources, directory):
        self.user, self.gdi = scope['user'], scope['gdi']
        self.sources = {}
        self.target = None
        for i, source in enumerate(sources):
            colors = source['rgba']
            data = (struct.pack('<2sIHHI', b'BM', 1334, 0, 0, 1078)
                    + struct.pack('<IiiHHIIiiII', 40, 256, 1, 1, 8, 0, 256, 0, 0, 256, 0)
                    + bytes(v for j in range(256) for v in [colors[j * 4 + 2], colors[j * 4 + 1], colors[j * 4], 0])
                    + bytes(range(256)))
            file = directory / f'palette-{i}.bmp'
            file.write_bytes(data)
            source['stripSha256'] = digest(data)
            image = self.user.LoadImageA(None, str(file).encode('mbcs'), 0, 0, 0, 0x2010)
            if not image:
                raise c.WinError(c.get_last_error())
            dc = self.gdi.CreateCompatibleDC(None)
            if not dc:
                self.gdi.DeleteObject(image)
                raise c.WinError(c.get_last_error())
            old = self.gdi.SelectObject(dc, image)
            self.sources[i] = (image, dc, old)

    def close_target(self):
        if self.target:
            image, dc, old, _ = self.target
            self.gdi.SelectObject(dc, old)
            self.gdi.DeleteObject(image)
            self.gdi.DeleteDC(dc)
            self.target = None

    def set_target(self, colors):
        self.close_target()
        bgr = bytes(v for i in range(256) for v in [colors[i * 4 + 2], colors[i * 4 + 1], colors[i * 4], 0])
        info = c.create_string_buffer(struct.pack('<IiiHHIIiiII', 40, 256, -1, 1, 8, 0, 0, 0, 0, 256, 0) + bgr)
        bits = c.c_void_p()
        image = self.gdi.CreateDIBSection(None, info, 0, c.byref(bits), None, 0)
        if not image:
            raise c.WinError(c.get_last_error())
        dc = self.gdi.CreateCompatibleDC(None)
        if not dc:
            self.gdi.DeleteObject(image)
            raise c.WinError(c.get_last_error())
        old = self.gdi.SelectObject(dc, image)
        self.target = (image, dc, old, bits)

    def observe(self, source):
        _, dc, _, bits = self.target
        if not self.gdi.StretchBlt(dc, 0, 0, 256, 1, self.sources[source][1], 0, 0, 256, 1, 0xcc0020):
            raise c.WinError(c.get_last_error())
        self.gdi.GdiFlush()
        return c.string_at(bits.value, 256)

    def close(self):
        self.close_target()
        for image, dc, old in self.sources.values():
            self.gdi.SelectObject(dc, old)
            self.gdi.DeleteObject(image)
            self.gdi.DeleteDC(dc)
        self.sources.clear()


def observe(args):
    scope, selection, evidence = load_definitions()
    manifest, r = scope['manifest'], scope['rules']['battle']['rendering']
    selection, evidence = retained_evidence(SOURCE.read_bytes(), manifest, selection, evidence)
    palette = lru_cache(None)(scope['palette'])

    @lru_cache(None)
    def read(resource):
        raw = scope['path'](resource).read_bytes()
        assert digest(raw) == manifest['resources'][resource]['sha256'], resource
        return raw

    entries = []
    for group in GROUPS:
        values = r[group] if isinstance(r[group], list) else [r[group]]
        assert selection[group] == [v['resource'] for v in values], group
        for index, meta in enumerate(values):
            entries.append({'group': group, 'index': index, **meta,
                            'allocationMode': 2 if group in ['cards', 'selectedCards', 'attackButton', 'timeDigits'] else 0})
    images, pixels, source_palettes, source_ids = {}, {}, [], {}
    for resource in sorted({entry['resource'] for entry in entries}):
        raw = read(resource)
        assert raw[:2] == b'BM' and struct.unpack_from('<HI', raw, 28) == (8, 0), resource
        width, height = struct.unpack_from('<ii', raw, 18)
        assert width > 0 and height > 0
        pitch, start = (width + 3) & ~3, struct.unpack_from('<I', raw, 10)[0]
        plane = b''.join(raw[start + y * pitch:start + y * pitch + width] for y in reversed(range(height)))
        pixels[resource] = plane
        colors = bytes(palette(resource))
        if colors not in source_ids:
            source_ids[colors] = len(source_palettes)
            source_palettes.append({'sha256': digest(colors), 'rgba': list(colors)})
        roles = [row for row in entries if row['resource'] == resource]
        transparent = roles[0]['transparent']
        assert all(row['transparent'] == transparent for row in roles), resource
        images[resource] = {'sourceSha256': digest(raw), 'width': width, 'height': height,
            'sourcePalette': source_ids[colors], 'sourceIndexCounts': sorted(collections.Counter(plane).items()),
            'sourceFirstPixel': plane[0], 'transparent': transparent,
            'roles': [{'group': row['group'], 'index': row['index'], 'allocationMode': row['allocationMode']} for row in roles]}

    construction_resources = set(selection['backgrounds'] + [selection['panelPalette'], selection['cardPalette']]
                                 + selection['enemyActors'] + sum(selection['actors'], []))
    construction_sources = {resource: {'sourceSha256': digest(read(resource)), 'paletteSha256': digest(palette(resource))}
                            for resource in sorted(construction_resources)}
    requested = [tuple(map(int, key.split(':'))) for key in CASES] if args.cases_only else [
        (bg, sex, cl, enemy) for bg in range(9) for sex in range(2) for cl in range(31) for enemy in range(15)]
    palettes, palette_ids, contexts = [], {}, {}
    applicable = {}
    for bg in range(9):
        applicable[bg] = sorted({entry['resource'] for entry in entries
            if entry['group'] not in ['backgrounds', 'backgroundOverlays'] or entry['index'] == bg})
    tasks = set()
    for bg, sex, cl, enemy in requested:
        colors = bytearray(palette(selection['backgrounds'][bg]))
        for resource, first, last in [(selection['panelPalette'], 142, 161), (selection['cardPalette'], 202, 254),
                                     (selection['enemyActors'][enemy], 102, 141), (selection['actors'][sex][cl], 162, 201)]:
            colors[first * 4:(last + 1) * 4] = palette(resource)[first * 4:(last + 1) * 4]
        colors = bytes(colors)
        if colors not in palette_ids:
            palette_ids[colors] = len(palettes)
            palettes.append({'sha256': digest(colors), 'rgba': list(colors)})
        target = palette_ids[colors]
        groups = sorted({images[resource]['sourcePalette'] for resource in applicable[bg]})
        tasks.update((target, group) for group in groups)
        contexts[f'{bg}:{sex}:{cl}:{enemy}'] = {'background': bg, 'sex': sex, 'playerClass': cl,
            'enemy': enemy, 'palette': target, 'observations': {}, 'sourcePaletteGroups': groups}
    tasks = sorted(tasks)
    coverage = {'complete': not args.cases_only, 'contexts': len(contexts), 'expectedContexts': 8370,
        'backgrounds': 9, 'sexes': 2, 'playerClasses': 31, 'enemies': 15,
        'resources': len(images), 'entries': len(entries), 'sourcePaletteGroups': len(source_palettes),
        'uniqueTargetPalettes': len(palettes), 'requiredGdiStripObservations': len(tasks),
        'unrestrictedCartesianPairs': len(palettes) * len(source_palettes)}
    print(json.dumps({'phase': 'planned', **coverage}), flush=True)
    if args.estimate:
        return None

    cache, cache_file = {}, None
    fingerprint = {'formatVersion': 1, 'exporterSha256': digest(Path(__file__).read_bytes()),
                   'helperSha256': digest(HELPER.read_bytes()), 'sourceSha256': SOURCE_SHA256,
                   'platform': platform.platform()}
    if args.resume:
        cache_path = Path(args.resume).resolve()
        assert cache_path.is_relative_to((ROOT / 'output/audit24').resolve()), 'Cache must stay in output/audit24'
        cache_path.parent.mkdir(parents=True, exist_ok=True)
        if cache_path.exists():
            lines = cache_path.read_bytes().splitlines(keepends=True)
            assert json.loads(lines[0]) == fingerprint, 'Resume cache fingerprint differs'
            valid = len(lines)
            if lines and not lines[-1].endswith(b'\n'):
                valid -= 1
                cache_path.write_bytes(b''.join(lines[:valid]))
            for line in lines[1:valid]:
                key, mapping = json.loads(line)
                cache[key] = bytes.fromhex(mapping)
                assert len(cache[key]) == 256
        else:
            cache_path.write_text(json.dumps(fingerprint, separators=(',', ':')) + '\n', encoding='utf8')
        cache_file = cache_path.open('a', encoding='utf8', newline='\n')
    observations, index_maps, map_ids, lookup = [], [], {}, {}
    started, fresh, resumed = time.monotonic(), 0, 0
    with tempfile.TemporaryDirectory(prefix='virtual-life-retained-gdi-') as temporary:
        directory = Path(temporary).resolve()
        assert directory.parent == Path(tempfile.gettempdir()).resolve()
        assert directory.name.startswith('virtual-life-retained-gdi-')
        engine = StripGdi(scope, source_palettes, directory)
        active_target = None
        try:
            for count, (target, group) in enumerate(tasks, 1):
                key = source_palettes[group]['sha256'] + ':' + palettes[target]['sha256']
                mapping = cache.get(key)
                if mapping is None:
                    if active_target != target:
                        engine.set_target(palettes[target]['rgba'])
                        active_target = target
                    mapping = engine.observe(group)
                    fresh += 1
                    if cache_file:
                        cache_file.write(json.dumps([key, mapping.hex()], separators=(',', ':')) + '\n')
                else:
                    resumed += 1
                if mapping not in map_ids:
                    map_ids[mapping] = len(index_maps)
                    index_maps.append(list(mapping))
                lookup[group, target] = len(observations)
                observations.append({'sourcePalette': group, 'palette': target,
                                     'indexMap': map_ids[mapping], 'mappedIndicesSha256': digest(mapping)})
                if count % 1000 == 0 or count == len(tasks):
                    if cache_file:
                        cache_file.flush()
                    elapsed = time.monotonic() - started
                    print(json.dumps({'phase': 'gdi', 'observed': count, 'total': len(tasks), 'fresh': fresh,
                        'resumed': resumed, 'elapsedSeconds': round(elapsed, 3), 'indexMaps': len(index_maps),
                        'estimatedRemainingSeconds': round((len(tasks) - count) * elapsed / count, 3)}), flush=True)
        finally:
            engine.close()
            if cache_file:
                cache_file.close()
    for row in contexts.values():
        row['observations'] = {str(group): lookup[group, row['palette']] for group in row.pop('sourcePaletteGroups')}

    def mapping(context, resource):
        row = contexts[context]
        return index_maps[observations[row['observations'][str(images[resource]['sourcePalette'])]]['indexMap']]

    # Cross every real source BMP and every distinct mapping of its USED
    # indices. Unused strip entries do not multiply otherwise identical checks.
    checks, patterns = set(), {}
    visible_summary, key_differences, dynamic_indices = {}, 0, set()
    for context, row in contexts.items():
        colors = palettes[row['palette']]['rgba']
        for resource in applicable[row['background']]:
            meta = images[resource]
            table = mapping(context, resource)
            used = [source for source, _ in meta['sourceIndexCounts']]
            signature = bytes(table[source] for source in used)
            patterns.setdefault((resource, signature), context)
            key = meta['sourceFirstPixel'] if meta['transparent'] == 'firstPixel' else meta['transparent']
            target_key = table[key] if meta['transparent'] == 'firstPixel' else key
            changed = 0
            for source, count in meta['sourceIndexCounts']:
                destination = table[source]
                before_keyed = source == key
                after_keyed = destination == target_key
                key_differences += count if before_keyed != after_keyed else 0
                if not after_keyed:
                    dynamic_indices.add(destination)
                before = None if before_keyed else colors[source * 4:source * 4 + 4]
                after = None if after_keyed else colors[destination * 4:destination * 4 + 4]
                if before != after:
                    changed += count
            if changed:
                summary = visible_summary.setdefault(resource, {'contexts': 0, 'backgrounds': {}, 'pixelComparisons': 0,
                                                                 'mappedSource255Destinations': set()})
                summary['contexts'] += 1
                summary['backgrounds'][str(row['background'])] = summary['backgrounds'].get(str(row['background']), 0) + 1
                summary['pixelComparisons'] += changed
                if 255 in used:
                    summary['mappedSource255Destinations'].add(table[255])
    checks.update((context, resource) for (resource, _), context in patterns.items())
    for context in [*CASES, PUBLIC_CONTEXT]:
        if context in contexts:
            checks.update((context, resource) for resource in applicable[3])
    print(json.dumps({'phase': 'full-bitmap-plan', 'checks': len(checks),
                      'usedMappingPatterns': len(patterns), 'resources': len({resource for _, resource in checks})}), flush=True)
    full_checks = []
    for count, (context, resource) in enumerate(sorted(checks), 1):
        row, meta = contexts[context], images[resource]
        colors = palettes[row['palette']]['rgba']
        observed = scope['translate'](resource, bytearray(colors))
        table = mapping(context, resource)
        expected_pairs = [[source, table[source]] for source, _ in meta['sourceIndexCounts']]
        assert observed['indexMap'] == expected_pairs, (context, resource, 'real BMP differs from palette strip')
        expected_plane = bytes(table[index] for index in pixels[resource])
        assert observed['mappedIndicesSha256'] == digest(expected_plane), (context, resource, 'whole plane differs')
        target_key = table[meta['sourceFirstPixel']] if meta['transparent'] == 'firstPixel' else meta['transparent']
        rgba = bytes(v for index in expected_plane for v in [*colors[index * 4:index * 4 + 3], 0 if index == target_key else 255])
        full_checks.append({'context': context, 'resource': resource, 'indexMap': observed['indexMap'],
            'mappedIndicesSha256': observed['mappedIndicesSha256'], 'destinationKey': target_key,
            'rgbaSha256': digest(rgba), 'helperNumericKeyOneRgbaSha256': observed['rgbaSha256']})
        if count % 100 == 0 or count == len(checks):
            print(json.dumps({'phase': 'full-bitmap', 'observed': count, 'total': len(checks)}), flush=True)
    cases = {}
    panel = 'install/pm0e/pm0e11.bmp'
    case_contexts = list(zip(['maleIntro', 'femaleIntro'], CASES))
    if PUBLIC_CONTEXT in contexts:
        case_contexts.append(('publicFemaleIntro', PUBLIC_CONTEXT))
    for label, context in case_contexts:
        table, meta = mapping(context, panel), images[panel]
        colors = palettes[contexts[context]['palette']]['rgba']
        points = [(at % meta['width'], at // meta['width']) for at, value in enumerate(pixels[panel])
                  if value == 255 and at % meta['width'] < 105]
        assert len(points) == 724 and table[255] == 45
        cases[label] = {'context': context, 'resource': panel, 'x': 0, 'y': 356, 'sourceIndex': 255,
            'sourceRegion': {'x': 0, 'y': 0, 'width': 105, 'height': 104}, 'pixels': len(points),
            'destinationIndex': table[255], 'expectedRgba': colors[table[255] * 4:table[255] * 4 + 4],
            'currentDirectRgba': colors[255 * 4:256 * 4], 'firstPoint': [points[0][0], points[0][1] + 356],
            'reachability': 'Controlled new-game input seed 3, stage 2, career -1, visits 1; separate original x86 fixture establishes reachability. This is not an existing public life-probe capture.'}
        if context == PUBLIC_CONTEXT:
            cases[label]['reachability'] = 'Unchanged public event-choice capture followed by 1004 normal commands, reaching turn 35 BG3 Intro. The browser imports the exact 942-command prefix and uses the real stop-spirit-slots control, then the final 61 ticks. No forced die, cheat, or save-field rewrite is used.'
            cases[label]['publicProvenance'] = {
                'originalSource': 'output/life-probes/activities/event-choice.state.json',
                'originalSourceSha256': '7936afca27694d9e7e2c4cacb39ab21e0ddc9d17cfbe3fecaa173eee32f31035',
                'trace': 'output/audit24/public-bg3-route.json',
                'traceSha256': '390f08ae8ed8ec26293bc2a46993e5ce748b75b9d32643f28f6ff8dac3851ddf',
                'commands': 1004, 'browserPrefixCommands': 942,
                'target': 'output/audit24/public-bg3-intro.state.json',
                'targetSha256': '5fb55dda3e6ee48328d0eb0f02fa645fb3a2f031a681043b02b4eaf79b46c217',
                'stage': 5, 'career': -1, 'turn': 35, 'clockMs': 27, 'showOpening': False, 'help': False,
                'verificationBoundary': 'These hashes identify the separately replayed public route. This exporter re-observes GDI; it does not execute the public gameplay trace.',
            }
    for summary in visible_summary.values():
        summary['mappedSource255Destinations'] = sorted(summary['mappedSource255Destinations'])
    effects = set(sum(selection['strongEffects'], []) + sum(selection['enemyEffects'], [])
                  + selection['elementEffects'] + selection['shields'] + selection['godEffects'])
    effect_palettes = {resource: {'sourceSha256': digest(read(resource)), 'first': 62, 'last': 101,
                                 'rgba': list(palette(resource)[62 * 4:102 * 4])} for resource in sorted(effects)}
    coverage.update(gdiStripObservations=len(observations), uniqueIndexMaps=len(index_maps),
                    fullImageCrossChecks=len(full_checks), uniqueFullImagesChecked=len({row['resource'] for row in full_checks}),
                    realImageUsedMappingPatterns=len(patterns))
    return {'formatVersion': 1, 'sourceSha256': SOURCE_SHA256, 'platform': platform.platform(),
        'helperSha256': digest(HELPER.read_bytes()), 'method': __doc__, 'coverage': coverage,
        'sourceEvidence': evidence, 'selection': {key: selection[key] for key in GROUPS},
        'entries': entries, 'images': images, 'sourcePalettes': source_palettes,
        'constructionSources': construction_sources, 'palettes': palettes, 'observations': observations,
        'indexMaps': index_maps, 'contexts': contexts, 'effectPalettes': effect_palettes,
        'fullImageCrossChecks': full_checks, 'cases': cases,
        'findings': {'keyDifferencePixelComparisons': key_differences, 'visibleDifferenceResources': visible_summary},
        'dynamicStability': {'effectBand': [62, 101], 'effectResources': len(effect_palettes),
            'usedOpaqueDestinationIndices': sorted(dynamic_indices),
            'usedOpaqueDestinationsInsideEffectBand': sorted(dynamic_indices & set(range(62, 102))),
            'allOpaqueDestinationsOutsideEffectBand': not bool(dynamic_indices & set(range(62, 102)))},
        'equivalence': [
            'Source groups require byte-identical complete 256-entry source palettes; target groups require byte-identical complete construction palettes.',
            'Each required source/target pair is an actual original-flag LoadImageA and StretchBlt observation of all 256 source indices. Only 13 immutable source-strip files/DCs are created; each target uses a fresh DIB/DC.',
            'Each context includes all retained fixed BMPs and only its selected background plus selected overlay when background<5; no cross-background bitmap is constructed by the original.',
            'Every real BMP is cross-checked for every distinct mapping of all source indices actually used by that bitmap, plus every selected real BMP in both controlled BG3 before contexts and the independently reached public BG3 context.',
            'Runtime rendering catalogs and product decoders are never consulted for expected destination indices.',
        ],
        'limits': [
            'Modern Windows offscreen GDI baseline, not a Win9x screen capture or original game process.',
            'Complete declared constructor context coverage does not claim every context is naturally reachable.',
            'Controlled BG3 before cases are distinct from a public normal-play browser route.',
            'This fixture concerns retained ordinary-battle BMPs; expression and VS portraits retain their separate fixtures.',
        ]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--cases-only', action='store_true')
    parser.add_argument('--estimate', action='store_true', help='Enumerate palettes/pairs without making GDI observations')
    parser.add_argument('--resume', metavar='CACHE', help='Resume actual observations bound to all source/tool hashes; cache must be in output/audit24')
    parser.add_argument('--check', action='store_true', help='Fresh GDI re-observation; never read a resume cache')
    args = parser.parse_args()
    if args.check and args.resume:
        parser.error('--check cannot use --resume; verification requires fresh GDI observations')
    result = observe(args)
    if result is None:
        return
    encoded = (json.dumps(result, separators=(',', ':')) + '\n').encode('utf8')
    if args.check:
        assert OUTPUT.read_bytes() == encoded, 'Retained GDI output differs; review before regeneration'
    else:
        with tempfile.NamedTemporaryFile(mode='wb', dir=OUTPUT.parent, prefix=OUTPUT.name + '.', suffix='.tmp', delete=False) as output:
            pending = Path(output.name).resolve()
            assert pending.parent == OUTPUT.parent.resolve()
            output.write(encoded)
        pending.replace(OUTPUT)
    print(json.dumps({'phase': 'complete', 'check': args.check, 'fixtureSha256': digest(encoded),
                      **result['coverage'], 'dynamicStability': result['dynamicStability'], 'cases': result['cases']}), flush=True)


if __name__ == '__main__':
    main()
