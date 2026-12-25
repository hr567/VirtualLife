"""Observe ordinary-battle expression BMP construction palettes through GDI.

The matrix covers every background/sex/player-class/enemy palette combination.
Original stage-first portrait selection is separate from career-first actor
selection. Full source palettes and full target palettes identify each GDI
observation; every original portrait is also cross-checked as a real bitmap.
Modern Windows offscreen GDI baseline, not a historical Win9x display capture.
No original game process, GUI, or display-mode change is used.
"""
import argparse
import collections
import hashlib
import json
import platform
import struct
import tempfile
from functools import lru_cache
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
OUTPUT = ROOT / 'tests/fixtures/original-battle-portraits-gdi.json'
HELPER = ROOT / 'tests/tools/original/export-native-ui-gdi.py'
SOURCE = ROOT / 'research/original/N2Game.exe'
SOURCE_SHA256 = 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0'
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

    def name(address):
        value = code(address, 128).split(b'\0', 1)[0].decode('gbk').replace('\\', '/').lower().lstrip('./')
        while '//' in value:
            value = value.replace('//', '/')
        return next(resource for resource in [value, 'install/' + value, 'cd/data/' + value, 'cd/' + value]
                    if resource in manifest['resources'])

    def pointer(address):
        return name(struct.unpack('<I', code(address, 4))[0])

    selection = {
        'backgrounds': [pointer(0x4801f8 + i * 4) for i in range(9)],
        'panelPalette': name(0x480110), 'cardPalette': pointer(0x48003c),
        'actors': [[pointer(0x4810c0 + (sex * 31 + cl) * 20) for cl in range(31)] for sex in range(2)],
        'enemyActors': [pointer(0x4815c0 + enemy * 20) for enemy in range(15)],
        'enemyPortraits': [[pointer(0x482c74 + (enemy * 4 + pose) * 4) for pose in range(4)] for enemy in range(15)],
        'careerPortraits': [[[pointer(0x4828b4 + ((sex * 30 + career) * 4 + pose) * 4)
                              for pose in range(4)] for career in range(25)] for sex in range(2)],
        'studentPortraits': [[[pointer(address + sex * 0x78 * 4 + pose * 4) for pose in range(4)]
                             for address in [0x482a84, 0x482a54, 0x482a64, 0x482a74, 0x482a44]] for sex in range(2)],
        'strongEffects': [[name(0x480238 + (sex * 31 + cl) * 60) for cl in range(31)] for sex in range(2)],
        'enemyEffects': [[name(0x4816f0 + (enemy * 2 + effect) * 60) for effect in range(2)] for enemy in range(15)],
        'elementEffects': [pointer(0x481598 + i * 4) for i in range(5)],
        'shields': [pointer(0x4831e4 + i * 4) for i in range(2)],
        'godEffects': [pointer(0x4831d0 + i * 4) for i in range(3)],
        'portraitSelection': 'stage 0..4 selects studentPortraits[sex][stage] regardless of career; stage >4 selects studentPortraits[sex][4] if career==-1, otherwise careerPortraits[sex][playerClass]',
        'actorClassSelection': 'career if career>=0; otherwise stage+25 for stage<=5, or 30 for stage>5',
    }
    calls = [
        ('main full background palette', 0x433785, 0x456cd0),
        ('panel palette 142..161', 0x43379f, 0x456d30),
        ('card palette 202..254', 0x4337bb, 0x456d30),
        ('enemy actor palette 102..141', 0x4337d3, 0x456dd0),
        ('player actor palette 162..201', 0x4337ef, 0x456dd0),
        ('intro without palette changes', 0x43398d, 0x432f10),
        ('retained bitmap construction after intro', 0x433992, 0x42f400),
        ('enemy expression mode-2 constructor', 0x42f60d, 0x458830),
        ('enemy expression destination key 1', 0x42f624, 0x458b20),
        ('student stage 0 constructor', 0x42f68b, 0x458830),
        ('student stage 1 constructor', 0x42f6e7, 0x458830),
        ('student stage 2 constructor', 0x42f743, 0x458830),
        ('student stage 3 constructor', 0x42f79f, 0x458830),
        ('student stage 4 constructor', 0x42f7f7, 0x458830),
        ('older unemployed constructor', 0x42f864, 0x458830),
        ('career constructor', 0x42f8b0, 0x458830),
        ('player expression destination key 1', 0x42f8c3, 0x458b20),
        ('later dynamic effect palette 62..101', 0x4339a8, 0x456dd0),
        ('bitmap GDI loader', 0x458a03, 0x45cf40),
        ('all allocation modes converge on GDI copy', 0x45d07b, 0x45d150),
    ]
    instructions = []
    for label, address, target in calls:
        data = code(address, 5)
        assert data[0] == 0xe8 and address + 5 + struct.unpack_from('<i', data, 1)[0] == target, label
        instructions.append({'label': label, 'address': f'{address:08X}', 'target': f'{target:08X}', 'bytes': data.hex()})
    mode_addresses = [0x42f5f7, 0x42f66f, 0x42f6cb, 0x42f727, 0x42f783, 0x42f7db, 0x42f848, 0x42f894]
    assert all(code(address, 2) == b'\x6a\x02' for address in mode_addresses)
    ranges = [('career-first class selection', 0x4330f0, 0x433122),
              ('main palette and retained bitmap construction order', 0x433748, 0x4339ad),
              ('complete retained BMP constructors', 0x42f400, 0x42fc30),
              ('intro including optional help', 0x432de0, 0x4330f0),
              ('actor redraw without palette installation', 0x430ac0, 0x430f00),
              ('all allocation modes and GDI copy', 0x45cf40, 0x45d260)]
    return selection, {'calls': instructions,
        'modeTwoInstructions': [{'address': f'{address:08X}', 'bytes': code(address, 2).hex()} for address in mode_addresses],
        'ranges': [{'label': label, 'start': f'{start:08X}', 'endExclusive': f'{end:08X}',
                    'bytesSha256': digest(code(start, end - start))} for label, start, end in ranges],
        'staticInterpretation': [
            'Main battle installs background, panel, card, enemy-actor, and player-actor palette bands before constructing retained expression BMPs.',
            '0042F400 and the preceding intro/help drawing routines do not install another display palette.',
            'All expression constructors use mode 2, which selects allocation capabilities and still converges on the shared GDI conversion.',
            'Numeric destination color key 1 is applied after GDI conversion.',
            'Later effects replace 62..101 without recreating these BMP surfaces; keep their construction-time numeric mapping.',
            'Portrait selection is stage-first; actor selection is career-first. Early-stage positive-career inputs therefore use a career actor palette with a student portrait.',
        ]}


def observe(cases_only=False):
    scope = {'__file__': str(HELPER), '__name__': 'battle_portraits_gdi_helpers'}
    exec(compile(HELPER.read_text(encoding='utf8').split("if '--shell' in sys.argv:")[0], str(HELPER), 'exec'), scope)
    raw_palette, translate, original_path = [scope[key] for key in ['palette', 'translate', 'path']]
    palette = lru_cache(None)(raw_palette)
    manifest, rules = scope['manifest'], scope['rules']['battle']['rendering']
    selection, evidence = original_evidence(SOURCE.read_bytes(), manifest)
    for key in ['enemyPortraits', 'careerPortraits', 'studentPortraits']:
        def resource_ids(value):
            return value['resource'] if isinstance(value, dict) else [resource_ids(child) for child in value]
        assert selection[key] == resource_ids(rules[key]), key
    assert selection['backgrounds'] == [v['resource'] for v in rules['backgrounds']]
    assert selection['panelPalette'] == rules['panels'][2]['resource']
    assert selection['cardPalette'] == rules['cards'][0]['resource']
    assert selection['actors'] == [[v[0]['resource'] for v in sex] for sex in rules['actors']]
    assert selection['enemyActors'] == [v[0]['resource'] for v in rules['enemyActors']]
    assert selection['strongEffects'] == [[v['resource'] for v in sex] for sex in rules['playerStrongEffects']]
    assert selection['enemyEffects'] == [[v['resource'] for v in enemy] for enemy in rules['enemyStrongEffects']]
    for key in ['elementEffects', 'shields', 'godEffects']:
        assert selection[key] == [v['resource'] for v in rules[key]]

    @lru_cache(None)
    def read(resource):
        data = original_path(resource).read_bytes()
        assert digest(data) == manifest['resources'][resource]['sha256'], resource
        return data

    resource_contexts = {}
    for enemy, portraits in enumerate(selection['enemyPortraits']):
        for resource in portraits: resource_contexts.setdefault(resource, f'0:0:0:{enemy}')
    for sex in range(2):
        for career, portraits in enumerate(selection['careerPortraits'][sex]):
            for resource in portraits: resource_contexts.setdefault(resource, f'0:{sex}:{career}:0')
        for stage, portraits in enumerate(selection['studentPortraits'][sex]):
            for resource in portraits: resource_contexts.setdefault(resource, f'0:{sex}:{stage + 25}:0')
    assert len(resource_contexts) == 300
    images, source_palettes, source_ids, image_pixels = {}, [], {}, {}
    for resource in sorted(resource_contexts):
        raw = read(resource)
        assert raw[:2] == b'BM' and struct.unpack_from('<HI', raw, 28) == (8, 0)
        width, height = struct.unpack_from('<ii', raw, 18)
        assert width in [47, 48] and height == 48
        pitch, start = (width + 3) & ~3, struct.unpack_from('<I', raw, 10)[0]
        pixels = b''.join(raw[start + y * pitch:start + y * pitch + width] for y in reversed(range(height)))
        image_pixels[resource] = pixels
        colors = bytes(palette(resource))
        key = digest(colors)
        if key not in source_ids:
            source_ids[key] = len(source_palettes)
            source_palettes.append({'sha256': key, 'rgba': list(colors)})
        images[resource] = {'sourceSha256': digest(raw), 'width': width, 'height': height,
            'sourcePalette': source_ids[key], 'sourceIndexCounts': [[index, count] for index, count in sorted(collections.Counter(pixels).items())]}
    assert len(source_palettes) == 2

    effects = set(sum(selection['strongEffects'], []) + sum(selection['enemyEffects'], [])
                  + selection['elementEffects'] + selection['shields'] + selection['godEffects'])
    effect_palettes = {resource: {'sourceSha256': digest(read(resource)), 'first': 62, 'last': 101,
                                 'rgba': list(palette(resource)[62 * 4:102 * 4])} for resource in sorted(effects)}
    construction_resources = set(selection['backgrounds'] + [selection['panelPalette'], selection['cardPalette']]
                                 + selection['enemyActors'] + sum(selection['actors'], []))
    construction_sources = {resource: {'sourceSha256': digest(read(resource)),
                                      'paletteSha256': digest(palette(resource))}
                            for resource in sorted(construction_resources)}
    palettes, palette_ids, contexts = [], {}, {}
    requested = [(4, 0, 27, 0), (6, 1, 27, 0)] if cases_only else [
        (background, sex, cl, enemy) for background in range(9) for sex in range(2)
        for cl in range(31) for enemy in range(15)]
    for background, sex, cl, enemy in requested:
        colors = bytearray(palette(selection['backgrounds'][background]))
        for resource, first, last in [(selection['panelPalette'], 142, 161), (selection['cardPalette'], 202, 254),
                                     (selection['enemyActors'][enemy], 102, 141), (selection['actors'][sex][cl], 162, 201)]:
            read(resource)
            colors[first * 4:(last + 1) * 4] = palette(resource)[first * 4:(last + 1) * 4]
        key = digest(colors)
        if key not in palette_ids:
            palette_ids[key] = len(palettes)
            palettes.append({'sha256': key, 'rgba': list(colors)})
        contexts[f'{background}:{sex}:{cl}:{enemy}'] = {'background': background, 'sex': sex,
            'playerClass': cl, 'enemy': enemy, 'palette': palette_ids[key], 'observations': {}}
    print(json.dumps({'phase': 'palettes', 'contexts': len(contexts), 'uniquePalettes': len(palettes),
                      'sourcePaletteGroups': len(source_palettes)}), flush=True)

    observations, index_maps, map_ids, lookup = [], [], {}, {}
    with tempfile.TemporaryDirectory(prefix='virtual-life-battle-portraits-gdi-') as temporary:
        temporary_path = Path(temporary).resolve()
        assert temporary_path.parent == Path(tempfile.gettempdir()).resolve()
        assert temporary_path.name.startswith('virtual-life-battle-portraits-gdi-')
        strips = {}
        scope['path'] = lambda resource: strips[resource] if resource in strips else original_path(resource)
        for group, source in enumerate(source_palettes):
            colors = source['rgba']
            data = (struct.pack('<2sIHHI', b'BM', 1334, 0, 0, 1078)
                    + struct.pack('<IiiHHIIiiII', 40, 256, 1, 1, 8, 0, 256, 0, 0, 256, 0)
                    + bytes(v for i in range(256) for v in [colors[i * 4 + 2], colors[i * 4 + 1], colors[i * 4], 0])
                    + bytes(range(256)))
            resource = f'portrait-source-palette-{group}'
            strips[resource] = temporary_path / f'palette-{group}.bmp'
            strips[resource].write_bytes(data)
            source['stripSha256'] = digest(data)
            for target, meta in enumerate(palettes):
                result = translate(resource, bytearray(meta['rgba']))
                assert [pair[0] for pair in result['indexMap']] == list(range(256))
                mapping = tuple(pair[1] for pair in result['indexMap'])
                if mapping not in map_ids:
                    map_ids[mapping] = len(index_maps)
                    index_maps.append(list(mapping))
                lookup[group, target] = len(observations)
                observations.append({'sourcePalette': group, 'palette': target, 'indexMap': map_ids[mapping],
                                     'mappedIndicesSha256': result['mappedIndicesSha256']})
                if (target + 1) % 1000 == 0:
                    print(json.dumps({'phase': 'gdi', 'sourcePalette': group, 'palettesObserved': target + 1,
                                      'indexMaps': len(index_maps)}), flush=True)
    for context in contexts.values():
        context['observations'] = {str(group): lookup[group, context['palette']] for group in range(len(source_palettes))}

    def mapping(context, resource):
        row = contexts[context]
        observation = observations[row['observations'][str(images[resource]['sourcePalette'])]]
        return index_maps[observation['indexMap']]

    checks = set() if cases_only else {(context, resource) for resource, context in resource_contexts.items()}
    for context in ['4:0:27:0', '6:1:27:0']:
        sex = contexts[context]['sex']
        checks.update((context, resource) for resource in selection['enemyPortraits'][0] + selection['studentPortraits'][sex][2])
    full_checks = []
    for context, resource in sorted(checks):
        colors = bytearray(palettes[contexts[context]['palette']]['rgba'])
        observed = translate(resource, colors)
        expected = mapping(context, resource)
        assert observed['indexMap'] == [[source, expected[source]] for source, _ in images[resource]['sourceIndexCounts']], (context, resource)
        full_checks.append({'context': context, 'resource': resource, 'indexMap': observed['indexMap'],
                            'mappedIndicesSha256': observed['mappedIndicesSha256'], 'rgbaSha256': observed['rgbaSha256']})

    cases = {}
    for name, context, sex, resource, effect in [
        ('sequence0Frame43', '4:0:27:0', 0, selection['studentPortraits'][0][2][0], selection['strongEffects'][0][27]),
        ('publicFemalePlaying', '6:1:27:0', 1, selection['studentPortraits'][1][2][0], selection['strongEffects'][1][27])]:
        colors = bytearray(palettes[contexts[context]['palette']]['rgba'])
        display = bytearray(colors)
        display[62 * 4:102 * 4] = bytes(effect_palettes[effect]['rgba'])
        observed = mapping(context, resource)
        pixels = image_pixels[resource]
        width = images[resource]['width']
        differences = [at for at, source in enumerate(pixels) if source != 1 and
                       display[source * 4:source * 4 + 4] != display[observed[source] * 4:observed[source] * 4 + 4]]
        first = differences[0]
        source, destination = pixels[first], observed[pixels[first]]
        cases[name] = {'context': context, 'sex': sex, 'stage': 2, 'career': -1, 'resource': resource,
            'resources': selection['studentPortraits'][sex][2], 'effect': effect,
            'directDisplayDifferencePixels': len(differences), 'sample': {'x': first % width, 'y': first // width,
                'source': source, 'destination': destination, 'sourceRgba': list(palette(resource)[source * 4:source * 4 + 4]),
                'constructionSourceRgba': list(colors[source * 4:source * 4 + 4]),
                'expectedRgba': list(display[destination * 4:destination * 4 + 4]),
                'currentDirectRgba': list(display[source * 4:source * 4 + 4])}}
    original_battle = ROOT / 'tests/fixtures/original-battle.json'
    original = json.loads(original_battle.read_text(encoding='utf8'))
    row = original['sequences'][0]['frames'][43]
    frame = dict(zip(original['frameFields'], row['after']))
    assert (row['time'], frame['background'], frame['playerClass'], frame['enemy'], frame['attackPhase'], frame['strongAttack']) == (4400, 4, 27, 0, 1, 1)
    cases['sequence0Frame43'].update(source='tests/fixtures/original-battle.json', sourceSha256=digest(original_battle.read_bytes()), sequence=0, frame=43, time=4400)
    cases['publicFemalePlaying'].update(source='output/life-probes/activities/battle-ordinary-playing.state.json',
        provenance='Existing public-command activity capture; browser validation checks its retained bytes independently. Reach the portraits through normal card selection and battle ticks.')

    used_destinations = set()
    source_used = [set(index for image in images.values() if image['sourcePalette'] == group
                       for index, _ in image['sourceIndexCounts']) for group in range(len(source_palettes))]
    for observation in observations:
        table = index_maps[observation['indexMap']]
        used_destinations.update(table[index] for index in source_used[observation['sourcePalette']])
    return {'formatVersion': 1, 'sourceSha256': SOURCE_SHA256, 'platform': platform.platform(),
        'helperSha256': digest(HELPER.read_bytes()), 'method': __doc__, 'sourceEvidence': evidence,
        'coverage': {'complete': not cases_only, 'contexts': len(contexts), 'expectedContexts': 8370,
            'backgrounds': 9, 'sexes': 2, 'playerClasses': 31, 'enemies': 15, 'resources': len(images),
            'uniqueTargetPalettes': len(palettes), 'sourcePaletteGroups': len(source_palettes),
            'gdiStripObservations': len(observations), 'uniqueIndexMaps': len(index_maps),
            'fullImageCrossChecks': len(full_checks), 'uniqueFullImagesChecked': len({row['resource'] for row in full_checks})},
        'selection': selection, 'images': images, 'sourcePalettes': source_palettes,
        'constructionSources': construction_sources,
        'palettes': palettes, 'observations': observations, 'indexMaps': index_maps, 'contexts': contexts,
        'effectPalettes': effect_palettes, 'fullImageCrossChecks': full_checks, 'cases': cases,
        'dynamicStability': {'effectBand': [62, 101], 'effectResources': len(effect_palettes),
            'usedDestinationIndices': sorted(used_destinations),
            'usedDestinationsInsideEffectBand': sorted(used_destinations & set(range(62, 102))),
            'allUsedDestinationsOutsideEffectBand': not bool(used_destinations & set(range(62, 102)))},
        'limits': [
            'Modern Windows offscreen GDI baseline; not a Win9x screen capture or an original game process.',
            'Palette contexts exhaust the declared matrix; this does not assert every context occurs during a natural playthrough.',
            'Early-stage positive-career inputs share career actor palettes but use original student portrait tables; both source-palette groups are observed for every target palette.',
            'One original expression bitmap, install/pm0e/an4.bmp, is 47x48; the other 299 are 48x48.',
            'The original x86 sequence establishes domain-frame reachability; the independent GDI fixture supplies the bitmap pixel oracle.',
            'This fixture concerns retained ordinary-battle expression portraits, not VS portraits or final battle.',
        ]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true', help='Re-observe without writing the fixture')
    parser.add_argument('--cases-only', action='store_true', help='Publish the two independent before cases before the complete matrix')
    args = parser.parse_args()
    result = observe(args.cases_only)
    if args.check:
        if json.loads(OUTPUT.read_text(encoding='utf8')) != result:
            raise SystemExit('Original battle portrait GDI observations differ; regenerate and review.')
    else:
        # Readers can keep using the previous complete fixture while a large
        # matrix is serialized. Replace only this exporter-owned destination.
        with tempfile.NamedTemporaryFile(mode='w', encoding='utf8', newline='\n',
                dir=OUTPUT.parent, prefix=OUTPUT.name + '.', suffix='.tmp', delete=False) as output:
            pending = Path(output.name).resolve()
            assert pending.parent == OUTPUT.parent.resolve()
            output.write(json.dumps(result, separators=(',', ':')) + '\n')
        pending.replace(OUTPUT)
    print(json.dumps({'verified': args.check, **result['coverage'], 'dynamicStability': result['dynamicStability'], 'cases': result['cases']}), flush=True)


if __name__ == '__main__':
    main()
