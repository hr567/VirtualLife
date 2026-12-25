"""Observe ordinary-battle hand cards, used cards and god-word bitmap calls.

The original x86 combat oracle and its input, clock, RNG and device return
contracts are unchanged. Distinct inert bitmap objects identify which original
resource was blitted; every existing oracle field is checked before publishing.
This runs isolated instructions in Unicorn and never launches the original GUI.
"""

import argparse
import hashlib
import importlib.util
import json
import struct
import sys
from pathlib import Path


sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[3]
import sys
sys.path.insert(0, str(ROOT / 'tools/resources'))
from source_paths import source_path
OUTPUT = ROOT / 'tests/fixtures/original-battle-card-draws.json'
BASELINE = ROOT / 'tests/fixtures/original-battle.json'
ORACLE = ROOT / 'tests/tools/original/original-battle-vectors.py'
SOURCE_SHA256 = 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0'
SPEC = importlib.util.spec_from_file_location('original_battle_vectors', ORACLE)
original = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(original)

HAND_SITES = {0x432933, 0x4329a6, 0x432b6c, 0x432b9f}
USED_SITE = 0x431f2f
GOD_SITES = {0x42f216, 0x42f24e}
CASES = [(0, 46), (19, 88), (9, 115)]


def digest(data):
    return hashlib.sha256(data).hexdigest()


def pe_bytes(address, size):
    return original.PE.get_data(address - original.PE.OPTIONAL_HEADER.ImageBase, size)


def resources_from_pe():
    manifest = json.loads((ROOT / 'framework/data/manifest.json').read_bytes())
    objects = {item['sha256']: item for item in manifest['objects']}

    def resource(address):
        pointer, = struct.unpack('<I', pe_bytes(address, 4))
        path = original.PE.get_string_at_rva(pointer - original.PE.OPTIONAL_HEADER.ImageBase)
        path = path.decode('gbk').replace('\\', '/').lower().lstrip('./')
        for candidate in [path, 'install/' + path, 'cd/data/' + path, 'cd/' + path]:
            if candidate in manifest['resources']:
                return candidate
        raise AssertionError(('unresolved original bitmap resource', path))

    selection = {name: [resource(table + slot * 4) for slot in range(count)]
                 for name, table, count in [('cards', 0x48003c, 15),
                                            ('selectedCards', 0x480078, 15),
                                            ('words', 0x483180, 16)]}
    sources = {}
    for name in sorted({name for values in selection.values() for name in values}):
        expected_hash = manifest['resources'][name]['sha256']
        data = (source_path(objects[expected_hash]['path'])).read_bytes()
        assert digest(data) == expected_hash, ('original bitmap bytes', name)
        assert data[:2] == b'BM'
        sources[name] = {'sourceSha256': expected_hash,
                         'width': struct.unpack_from('<i', data, 18)[0],
                         'height': struct.unpack_from('<i', data, 22)[0]}
    selection['cardPositions'] = [list(struct.unpack('<hh', pe_bytes(0x47ffb0 + slot * 4, 4)))
                                 for slot in range(5)]
    selection['selectedCardPositions'] = [list(struct.unpack('<hh', pe_bytes(0x47ffc4 + slot * 4, 4)))
                                         for slot in range(5)]
    selection['comboCardPositions'] = [
        [list(struct.unpack('<hh', pe_bytes(0x482d8c + (combo * 5 + slot) * 4, 4)))
         for slot in range(5)] for combo in range(5)]
    return selection, sources


class CardDrawMachine(original.BattleMachine):
    def __init__(self, selection, *args):
        self.bitmap_selection = selection
        self.bitmap_objects = {}
        self.track_objects = {}
        self.bitmap_draws = []
        self.animation_draws = []
        self.bitmap_frames = []
        self.phase_before = 0
        self.draw_order = 0
        super().__init__(*args)
        # Only replace graphics-device identities. Each object has the same
        # inert vtable and the original oracle's unchanged return contract.
        for family, table, object_base, count in [
            ('cards', 0x4ba450, 0x200c0000, 15),
            ('selectedCards', 0x4ba48c, 0x200c1000, 15),
            ('words', 0x4ba670, 0x200c2000, 16),
        ]:
            for kind in range(count):
                pointer = object_base + kind * 32
                original.put(self.vm, table + kind * 4, pointer)
                original.put(self.vm, pointer, 0x20000000)
                self.bitmap_objects[pointer] = (family, kind)
        self.track_objects = {pointer: (name, track) for name, (pointer, track) in self.tracks.items()}

    def hook(self, vm, address, size, data):
        if not self.active:
            return super().hook(vm, address, size, data)
        if address == 0x433c02:
            self.bitmap_draws = []
            self.animation_draws = []
            self.draw_order = 0
            self.phase_before = original.get(vm, 0x4ba6f2, 2)
        elif address == 0x30000010:
            identity = self.bitmap_objects.get(vm.reg_read(original.UC_X86_REG_ECX))
            if identity is not None:
                self.observe_bitmap(vm, *identity)
        elif address in [0x458550, 0x458570]:
            pointer = vm.reg_read(original.UC_X86_REG_ECX)
            identity = self.track_objects.get(pointer)
            if identity is not None:
                name, track = identity
                self.animation_draws.append({
                    'name': name, 'resource': track['resource'],
                    'frame': original.get(vm, pointer + 0x1c),
                    'x': original.get(vm, pointer + 0xc),
                    'y': original.get(vm, pointer + 0x10), 'order': self.draw_order,
                })
                self.draw_order += 1
        super().hook(vm, address, size, data)
        if address in [0x4345c8, 0x4345f3]:
            frame = self.rows[-1]
            after = frame['after']
            self.bitmap_frames.append({
                'index': len(self.rows) - 1, 'time': frame['time'],
                'select': frame['select'], 'attack': frame['attack'],
                'phaseBefore': self.phase_before,
                **{key: after[key] for key in [
                    'attackPhase', 'playerAttacking', 'enemyAttacking', 'cardCount',
                    'comboCount', 'godEffect', 'dealing', 'selected', 'cardX', 'cards',
                    'resultStarted', 'rngState', 'rngDraws',
                ]},
                'draws': self.bitmap_draws[:], 'animationDraws': self.animation_draws[:],
            })

    def observe_bitmap(self, vm, family, kind):
        stack = vm.reg_read(original.UC_X86_REG_ESP)
        return_site = original.get(vm, stack, signed=False)
        x, y = original.get(vm, stack + 4), original.get(vm, stack + 8)
        selected = family == 'selectedCards'
        if return_site in HAND_SITES:
            category = 'hand'
            # The settled-card loop keeps its slot in [ESP+14h] before the
            # three arguments and return address are pushed. Other hand loops
            # keep the slot in SI. Assert against original hand data as well.
            slot = original.get(vm, stack + 0x24) if return_site == 0x4329a6 else vm.reg_read(original.UC_X86_REG_ESI) & 0xffff
            assert 0 <= slot < 5
            assert family in ['cards', 'selectedCards']
            assert kind == original.get(vm, 0x4ba3f0 + slot * 12, 1)
            assert selected == (return_site == 0x432b6c)
        elif return_site == USED_SITE:
            category = 'used'
            slot = vm.reg_read(original.UC_X86_REG_EDI) & 0xffff
            assert 0 <= slot < 5 and family == 'cards'
            assert kind == original.get(vm, 0x4ba518 + slot * 12, 1)
            assert original.get(vm, 0x4ba6f4 + slot, 1) == 1
        elif return_site in GOD_SITES:
            category = 'god'
            assert family == 'words'
            effect = original.get(vm, 0x4ba664, 1)
            if return_site == 0x42f216:
                assert 0 <= kind < 4
                slot = kind
            else:
                assert 4 + effect * 4 <= kind < 8 + effect * 4
                slot = 4 + kind - (4 + effect * 4)
            assert (x, y) == ((100 if slot < 4 else 140) + (slot % 4) * 80,
                              50 if slot < 4 else 120)
        else:
            raise AssertionError(('unexpected tracked bitmap call', family, kind, hex(return_site)))
        self.bitmap_draws.append({
            'category': category, 'slot': slot, 'kind': kind, 'selected': selected,
            'x': x, 'y': y, 'resource': self.bitmap_selection[family][kind],
            'returnSite': f'{return_site:08X}', 'order': self.draw_order,
        })
        self.draw_order += 1


def expanded_frames(baseline, sequence, count):
    tracks = {}
    names = baseline['trackNames']
    for frame in sequence['frames'][:count]:
        after = dict(zip(baseline['frameFields'], frame['after'], strict=True))
        for index, value in after['tracks']:
            tracks[names[index]] = value
        after['tracks'] = dict(tracks)
        after['layers'] = [[names[layer[0]], *layer[1:]] for layer in after['layers']]
        yield {**frame, 'after': after}


def export():
    assert digest(original.SOURCE.read_bytes()) == SOURCE_SHA256
    baseline_bytes = BASELINE.read_bytes()
    baseline = json.loads(baseline_bytes)
    assert baseline['sourceSha256'] == SOURCE_SHA256
    call_sites = [(0x431f2c, 'ff5208'), (0x432930, 'ff5208'), (0x4329a3, 'ff5608'),
                  (0x432b69, 'ff5208'), (0x432b9c, 'ff5008'),
                  (0x42f213, 'ff5008'), (0x42f24b, 'ff5008')]
    for address, opcode in call_sites:
        assert pe_bytes(address, 3) == bytes.fromhex(opcode)
    for address, opcode in [(0x431edf, '66391dc6a74b00'), (0x431f36, '663b3dc6a74b00'),
                            (0x4340da, '66892dc6a74b00')]:
        assert pe_bytes(address, len(bytes.fromhex(opcode))) == bytes.fromhex(opcode)
    selection, sources = resources_from_pe()
    cases = []
    for sequence_index, count in CASES:
        sequence = baseline['sequences'][sequence_index]
        parameters = {key: sequence[key] for key in ['seed', 'input', 'persistent', 'step', 'mode']}
        machine = CardDrawMachine(selection, *parameters.values(), count)
        actual = machine.run()['frames']
        expected = list(expanded_frames(baseline, sequence, count))
        assert len(actual) == len(expected) == len(machine.bitmap_frames) == count
        for index, (observed, reference) in enumerate(zip(actual, expected, strict=True)):
            for key in ['time', 'select', 'attack']:
                assert observed[key] == reference[key], (sequence_index, index, key)
            assert observed['after'].keys() == reference['after'].keys()
            for key in baseline['frameFields']:
                assert observed['after'][key] == reference['after'][key], (sequence_index, index, key)
        cases.append({'sequence': sequence_index, **parameters, 'frames': machine.bitmap_frames})
    by_sequence = {case['sequence']: case['frames'] for case in cases}

    def drawings(sequence, index, category):
        return [draw for draw in by_sequence[sequence][index]['draws'] if draw['category'] == category]

    assert [(draw['kind'], draw['x'], draw['y']) for draw in drawings(0, 0, 'hand')] == [(0, 500, 378)]
    assert [(draw['kind'], draw['selected'], draw['x'], draw['y']) for draw in drawings(0, 18, 'hand')] == [
        (0, True, 125, 372), (3, False, 196, 378), (6, True, 259, 372)]
    assert by_sequence[0][18]['cardCount'] == 1
    for sequence, entry, first, last, next_frame, slots in [
        (0, 18, 19, 43, 44, [0, 2]), (19, 28, 29, 85, 86, [0, 1, 2, 3, 4]),
    ]:
        assert drawings(sequence, entry, 'used') == []
        assert drawings(sequence, next_frame, 'used') == []
        for index in range(first, last + 1):
            draws = drawings(sequence, index, 'used')
            assert [draw['slot'] for draw in draws] == slots
            combo = next(draw for draw in by_sequence[sequence][index]['animationDraws']
                         if draw['name'] == f'combo{len(slots)}')
            assert max(draw['order'] for draw in draws) < combo['order']
        assert by_sequence[sequence][last]['attackPhase'] == 1
    assert drawings(9, 89, 'god') == [] and drawings(9, 113, 'god') == []
    for index in range(90, 113):
        draws = drawings(9, index, 'god')
        assert [draw['kind'] for draw in draws] == [0, 1, 2, 3, 8, 9, 10, 11]
        god = next(draw for draw in by_sequence[9][index]['animationDraws'] if draw['name'] == 'god1')
        assert max(draw['order'] for draw in draws) < god['order']
    assert by_sequence[9][89]['attackPhase'] == 9
    assert by_sequence[9][112]['attackPhase'] == 0
    all_frames = [frame for case in cases for frame in case['frames']]
    return {
        'formatVersion': 1, 'sourceSha256': SOURCE_SHA256,
        'oraclePath': ORACLE.relative_to(ROOT).as_posix(), 'oracleSha256': digest(ORACLE.read_bytes()),
        'baselinePath': BASELINE.relative_to(ROOT).as_posix(), 'baselineSha256': digest(baseline_bytes),
        'method': 'Original x86 BattleMachine combat loop with distinct inert bitmap objects for original cards, selected cards and god words. Observe the unchanged virtual blit stub before its return; identify table entry by ECX and original hand/used slot by SI/DI or the native settled-card loop stack local. Reset observations at 00433C02; snapshot after the existing frame hook at 004345C8/004345F3. Resource names and layout tables are read directly from original PE pointers. Draws are actual calls, never inferred from post-tick flags.',
        'graphicsStubContract': {'vtable': '20000000', 'blitStub': '30000010', 'blitArgumentBytes': 12,
                                 'objects': [['cards', '004BA450', '200C0000', 15],
                                             ['selectedCards', '004BA48C', '200C1000', 15],
                                             ['words', '004BA670', '200C2000', 16]],
                                 'objectStride': 32, 'rulesInputsRngAndDeviceReturnsUnchanged': True},
        'frameIndexBase': 0,
        'drawOrderMeaning': 'Increasing original call order among the tracked bitmap and FLC draws. Repeated identical hand blits are retained.',
        'verification': {'matchedFrames': len(all_frames), 'matchedFrameFields': baseline['frameFields'],
                         'matchedTopLevelFields': ['time', 'select', 'attack'],
                         'trackDeltaExpanded': True, 'layerNamesExpanded': True,
                         'bitmapDrawCalls': sum(len(frame['draws']) for frame in all_frames),
                         'animationDrawCalls': sum(len(frame['animationDraws']) for frame in all_frames)},
        'callSites': [{'address': f'{address:08X}', 'returnSite': f'{address + 3:08X}', 'bytes': opcode}
                      for address, opcode in call_sites],
        'codeRanges': [{'start': f'{start:08X}', 'endExclusive': f'{end:08X}',
                        'bytesSha256': digest(pe_bytes(start, end - start))}
                       for start, end in [(0x431ed5, 0x432021), (0x432878, 0x432dca),
                                          (0x433f0e, 0x434186), (0x42f1f0, 0x42f334)]],
        'selection': selection, 'resources': sources, 'cases': cases,
        'limits': ['Observes device calls, not an original game window or a pixel screenshot.',
                   'Replays the first 46, 88 and 115 frames of existing sequences 0, 19 and 9; other sequences are not claimed as sampled.'],
    }


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true', help='re-execute and compare without writing')
    args = parser.parse_args()
    result = export()
    encoded = (json.dumps(result, ensure_ascii=False, separators=(',', ':')) + '\n').encode('utf8')
    if args.check:
        assert OUTPUT.read_bytes() == encoded, 'Original card draw fixture differs; review calls before regenerating'
    else:
        OUTPUT.write_bytes(encoded)
    print(json.dumps({'verified': True, 'frames': result['verification']['matchedFrames'],
                      'drawCalls': result['verification']['bitmapDrawCalls'],
                      'fixtureSha256': digest(encoded), 'check': args.check}), flush=True)
