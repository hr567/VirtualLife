"""Observe original ordinary-battle HUD calls without starting the original GUI.

Restore the HP bitmap loop and countdown/button helpers omitted by the old
combat oracle. Execute original constructors, cropping and drawing helpers;
only bitmap loading, device calls and the recorded input boundary are inert.
Every original gameplay, RNG, track and sound field is compared unchanged.
"""
import argparse
import copy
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
OUTPUT = ROOT / 'tests/fixtures/original-battle-hud-draws.json'
BASELINE = ROOT / 'tests/fixtures/original-battle.json'
ORACLE = ROOT / 'tests/tools/original/original-battle-vectors.py'
FILL_EVIDENCE = ROOT / 'tests/fixtures/original-battle-hud-fill.json'
SOURCE_SHA256 = 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0'
SPEC = importlib.util.spec_from_file_location('original_battle_vectors', ORACLE)
original = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(original)
from unicorn import UC_HOOK_MEM_WRITE

CASES = [(0, 146, [0, 1, 8, 9, 17, 18, 19, *range(140, 146)]),
         (1, 2020, list(range(2014, 2020))),
         (2, 562, [*range(179, 185), *range(557, 562)]),
         (5, 240, list(range(232, 240)))]
CACHED = {'playerWidth': (0x4ba6d8, 2), 'enemyWidth': (0x4ba4ec, 2),
          'playerBand': (0x4ba6ee, 2), 'playerRemainder': (0x4ba6ec, 2),
          'enemyBand': (0x4ba6d4, 2), 'enemyRemainder': (0x4ba650, 2)}
HUD_FIELDS = {name: original.FRAME_FIELDS[name] for name in [
    'displayedHp', 'displayedEnemyHp', 'hp', 'enemyHp', 'playerTenths', 'enemyTenths',
    'playerSeconds', 'enemySeconds', 'remaining', 'playerAttacking', 'enemyAttacking',
    'attackPhase', 'dealing', 'won', 'lost']}
HUD_FIELDS.update(CACHED)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def pe_bytes(address, size):
    return original.PE.get_data(address - original.PE.OPTIONAL_HEADER.ImageBase, size)


class HudMachine(original.BattleMachine):
    def __init__(self, selection, resources, selected_frames, *args):
        self.selection = selection
        self.resources = resources
        self.selected_frames = set(selected_frames)
        self.bitmap_objects = {}
        self.hud_frames = []
        self.draws_observed = []
        self.cached_writes = []
        self.input_queries = []
        self.button_invocations = []
        self.draw_order = 0
        self.record = False
        self.graphics_initializing = False
        self.allocator = 0x200c8000
        self.constructor_calls = []
        self.pending_fill = None
        self.fill_pixel_calls = 0
        self.total_bitmap_calls = 0
        self.total_fill_calls = 0
        self.reverse_fill_fallback_pixels = 0
        super().__init__(*args)
        vm = self.vm
        # Add addresses absent from the old optimized boundary hook list.
        for address in [0x430f20, 0x433f13, 0x458b00, 0x458b20, 0x458830, 0x45d746,
                        0x30000030, 0x458d70]:
            vm.hook_add(original.UC_HOOK_CODE, self.hook, begin=address, end=address)
        vm.hook_add(UC_HOOK_MEM_WRITE, self.memory_write)
        # Distinct identities for the ten HP surfaces, preserving the vtable.
        for index, resource in enumerate(selection['healthBars']):
            pointer = self.bitmap(0x200c0000 + index * 0x100, resource)
            original.put(vm, 0x4ba4f0 + index * 4, pointer)
        for index, resource in enumerate(selection['panels']):
            pointer = self.bitmap(0x200c1000 + index * 0x100, resource)
            original.put(vm, 0x4ba558 + index * 4, pointer)
        # A COM boundary underneath the actual 00458E40 fill implementation.
        original.put(vm, 0x200f4000 + 0xa8, 0x200c3000)
        original.put(vm, 0x200c3000, 0x200c3100)
        original.put(vm, 0x200c3100 + 0x14, 0x30000030)
        context = vm.context_save()
        self.graphics_initializing = True
        vm.reg_write(original.UC_X86_REG_ECX, 0x200f1000)
        self.call(0x459eb0, [0x200f2000, 465, 373, 1, 0x48b1a0])
        self.button_constructor = list(struct.unpack('<13I', vm.mem_read(0x200f1000, 52)))
        original.put(vm, 0x4ba5a4, 0x200c4000)
        vm.reg_write(original.UC_X86_REG_ECX, 0x200c4000)
        self.call(0x45a7d0, [0x200f2000, 0x48b190, 10])
        self.countdown_constructor = list(struct.unpack('<22I', vm.mem_read(0x200c4000, 88)))
        self.graphics_initializing = False
        vm.context_restore(context)
        self.initial_hud = self.hud_state()

    def bitmap(self, pointer, resource):
        image = self.resources[resource]
        original.put(self.vm, pointer, 0x20000000)
        original.put(self.vm, pointer + 4, image['width'])
        original.put(self.vm, pointer + 8, image['height'])
        for offset, value in [(0x18, 0), (0x1c, 0), (0x20, image['width']), (0x24, image['height'])]:
            original.put(self.vm, pointer + offset, value)
        self.bitmap_objects[pointer] = resource
        return pointer

    def hud_state(self):
        state = {name: original.get(self.vm, address, width)
                 for name, (address, width) in HUD_FIELDS.items()}
        return state

    def memory_write(self, vm, access, address, size, value, data):
        if not self.active or not self.record:
            return
        for name, (target, width) in CACHED.items():
            if address <= target and target + width <= address + size:
                self.cached_writes.append({'name': name, 'address': f'{target:08X}',
                    'instruction': f'{vm.reg_read(original.UC_X86_REG_EIP):08X}',
                    'before': original.get(vm, target, width),
                    'after': (value >> (8 * (target - address))) & ((1 << (8 * width)) - 1)})

    def observe_bitmap(self, vm):
        pointer = vm.reg_read(original.UC_X86_REG_ECX)
        resource = self.bitmap_objects.get(pointer)
        if resource is None:
            return
        sp = vm.reg_read(original.UC_X86_REG_ESP)
        return_site = original.get(vm, sp, signed=False)
        category = ('hp' if resource in self.selection['healthBars'] else
                    'button' if resource == self.selection['button'] else
                    'countdown' if resource == self.selection['countdown'] else 'panel')
        self.total_bitmap_calls += 1
        if self.record:
            crop = [original.get(vm, pointer + offset) for offset in [0x18, 0x1c, 0x20, 0x24]]
            draw = {'category': category, 'kind': 'bitmap', 'resource': resource,
                'x': original.get(vm, sp + 4), 'y': original.get(vm, sp + 8),
                'crop': crop, 'width': crop[2] - crop[0], 'height': crop[3] - crop[1],
                'returnSite': f'{return_site:08X}', 'order': self.draw_order}
            if category == 'button':
                draw['frame'] = crop[1] // self.resources[resource]['frameHeight']
                draw['inputRelease'] = self.attack
            self.draws_observed.append(draw)
        self.draw_order += 1

    def hook(self, vm, address, size, data):
        if self.graphics_initializing:
            sp = vm.reg_read(original.UC_X86_REG_ESP)
            if address == 0x45d746:
                pointer = self.allocator
                self.allocator += 0x200
                self.ret(value=pointer)
                return
            if address == 0x458830:
                path_pointer = original.get(vm, sp + 8, signed=False)
                resource = self.selection['pathPointers'][str(path_pointer)]
                pointer = self.bitmap(vm.reg_read(original.UC_X86_REG_ECX), resource)
                self.constructor_calls.append({'resource': resource, 'mode': original.get(vm, sp + 12),
                    'originalReturnSite': f'{original.get(vm, sp, signed=False):08X}'})
                self.ret(12, pointer)
                return
            if address == 0x458b20:
                self.ret(4)
                return
        if not self.active:
            return super().hook(vm, address, size, data)
        if address == 0x433c02:
            self.record = len(self.rows) in self.selected_frames
            self.draws_observed = []
            self.cached_writes = []
            self.input_queries = []
            self.button_invocations = []
            self.draw_order = 0
        elif address == 0x430f20:
            self.hud_before = self.hud_state()
        elif address == 0x45a090:
            if self.record:
                self.button_invocations.append({'beforeWords': list(struct.unpack('<13I', vm.mem_read(0x200f1000, 52))),
                    'beforeBytes': bytes(vm.mem_read(0x200f1000, 52)).hex(), 'releaseRequested': self.attack})
            return
        elif address == 0x433f13:
            # Guard branches also land here without calling the button helper.
            if self.record and self.button_invocations and 'afterWords' not in self.button_invocations[-1]:
                self.button_invocations[-1]['afterWords'] = list(struct.unpack('<13I', vm.mem_read(0x200f1000, 52)))
                self.button_invocations[-1]['afterBytes'] = bytes(vm.mem_read(0x200f1000, 52)).hex()
        elif address in [0x430f37, 0x42fc30]:
            # Execute the original HP loop and real countdown/button helpers.
            return
        elif address in [0x30000010, 0x30000020]:
            self.observe_bitmap(vm)
        elif address == 0x459a20:
            sp = vm.reg_read(original.UC_X86_REG_ESP)
            if original.get(vm, sp, signed=False) == 0x45a18b:
                # Replay exactly the old oracle's normal release contract.
                if self.record:
                    self.input_queries.append({'function': '00459A20', 'returnSite': '0045A18B',
                        'rect': [original.get(vm, sp + offset) for offset in [4, 8, 12, 16]],
                        'returned': int(self.attack), 'meaning': 'release within button rectangle'})
                self.ret(16, int(self.attack))
                return
        elif address in [0x4599b0, 0x4599e0]:
            sp = vm.reg_read(original.UC_X86_REG_ESP)
            caller = original.get(vm, sp, signed=False)
            if self.record and 0x45a090 <= caller < 0x45a2b1:
                self.input_queries.append({'function': f'{address:08X}', 'returnSite': f'{caller:08X}',
                    'rect': [original.get(vm, sp + offset) for offset in [4, 8, 12, 16]],
                    'returned': 0, 'meaning': 'unchanged old device contract'})
        elif address == 0x458e40:
            sp = vm.reg_read(original.UC_X86_REG_ESP)
            return_site = original.get(vm, sp, signed=False)
            self.pending_fill = {'category': 'cooldown' if return_site in [0x431478, 0x431516] else 'hp',
                'kind': 'fill', 'rect': [original.get(vm, sp + offset) for offset in [4, 8, 12, 16]],
                'colorIndex': original.get(vm, sp + 20), 'returnSite': f'{return_site:08X}',
                'order': self.draw_order}
            self.fill_pixel_calls = 0
            self.total_fill_calls += 1
            self.draw_order += 1
            return
        elif address == 0x30000030:
            sp = vm.reg_read(original.UC_X86_REG_ESP)
            rect_pointer = original.get(vm, sp + 8, signed=False)
            rect = list(struct.unpack('<4i', vm.mem_read(rect_pointer, 16)))
            flags = original.get(vm, sp + 20, signed=False)
            assert self.pending_fill is not None and rect == self.pending_fill['rect']
            assert flags == 0x1000400
            invalid = rect[0] >= rect[2] or rect[1] >= rect[3]
            self.pending_fill['deviceRect'] = rect
            self.pending_fill['deviceFlags'] = flags
            self.pending_fill['deviceReturn'] = 1 if invalid else 0
            self.pending_fill['fallbackPixels'] = []
            if self.record:
                self.draws_observed.append(self.pending_fill)
            self.ret(24, 1 if invalid else 0)
            return
        elif address == 0x458d70:
            # The original fallback is inclusive. Preserve its actual calls,
            # including any degenerate-rectangle behavior; never normalize.
            self.fill_pixel_calls += 1
            sp = vm.reg_read(original.UC_X86_REG_ESP)
            pixel = [original.get(vm, sp + offset) for offset in [4, 8, 12]]
            self.pending_fill['fallbackPixels'].append(pixel)
            rect = self.pending_fill['rect']
            if rect[0] > rect[2] or rect[1] > rect[3]:
                self.reverse_fill_fallback_pixels += 1
                raise AssertionError(('unexpected reverse fill fallback pixel', self.pending_fill))
            self.ret(12)
            return
        elif address in [0x458550, 0x458570]:
            if self.record:
                pointer = vm.reg_read(original.UC_X86_REG_ECX)
                for name, (obj, track) in self.tracks.items():
                    if pointer == obj:
                        self.draws_observed.append({'category': 'animation', 'name': name,
                            'resource': track['resource'], 'frame': original.get(vm, obj + 0x1c),
                            'x': original.get(vm, obj + 0xc), 'y': original.get(vm, obj + 0x10),
                            'order': self.draw_order})
                        break
            self.draw_order += 1
        super().hook(vm, address, size, data)
        if address in [0x4345c8, 0x4345f3] and self.record:
            frame = self.rows[-1]
            self.hud_frames.append({'index': len(self.rows) - 1, 'time': frame['time'],
                'select': frame['select'], 'attack': frame['attack'],
                'hudBefore': self.hud_before, 'hudAfter': self.hud_state(),
                'after': copy.deepcopy(frame['after']), 'draws': copy.deepcopy(self.draws_observed),
                'cachedWrites': self.cached_writes[:], 'inputQueries': self.input_queries[:],
                'buttonInvocations': copy.deepcopy(self.button_invocations)})


def resources_from_pe():
    manifest = json.loads((ROOT / 'framework/data/manifest.json').read_bytes())
    objects = {item['sha256']: item for item in manifest['objects']}

    def resource(address):
        name = original.PE.get_string_at_rva(address - original.PE.OPTIONAL_HEADER.ImageBase)
        name = name.decode('gbk').replace('\\', '/').lower().lstrip('./')
        return next(candidate for candidate in [name, 'install/' + name, 'cd/data/' + name, 'cd/' + name]
                    if candidate in manifest['resources'])

    health = [resource(struct.unpack('<I', pe_bytes(0x482fa8 + index * 4, 4))[0]) for index in range(10)]
    panels = [resource(0x4800c0 + index * 40) for index in range(8)]
    selection = {'healthBars': health, 'panels': panels,
                 'button': resource(0x48b1a0), 'countdown': resource(0x48b190),
                 'pathPointers': {str(address): resource(address) for address in [0x48b1a0, 0x48b190]}}
    sources = {}
    for name in sorted(set(health + panels + [selection['button'], selection['countdown']])):
        expected_hash = manifest['resources'][name]['sha256']
        data = (source_path(objects[expected_hash]['path'])).read_bytes()
        assert digest(data) == expected_hash and data[:2] == b'BM'
        sources[name] = {'sourceSha256': expected_hash, 'width': struct.unpack_from('<i', data, 18)[0],
                         'height': struct.unpack_from('<i', data, 22)[0]}
    sources[selection['button']]['frameHeight'] = sources[selection['button']]['height'] // 3
    sources[selection['countdown']]['frameHeight'] = sources[selection['countdown']]['height'] // 10
    return selection, sources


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


def export(case_specs):
    assert digest(original.SOURCE.read_bytes()) == SOURCE_SHA256
    baseline_bytes = BASELINE.read_bytes()
    baseline = json.loads(baseline_bytes)
    assert baseline['sourceSha256'] == SOURCE_SHA256
    fill_bytes = FILL_EVIDENCE.read_bytes()
    fill_evidence = json.loads(fill_bytes)
    assert digest(fill_bytes) == '691c5859be14b4cf7049d7624bb5be7e4eb83703d2e403dc44087c35c433e8c0'
    assert fill_evidence['sourceSha256'] == SOURCE_SHA256 and fill_evidence['fillFlags'] == '01000400'
    observed_fills = {row['name']: row for row in fill_evidence['observations'] if row['type'] == 'fill'}
    assert len(observed_fills) == 8 and all(row['mismatches'] == 0 for row in observed_fills.values())
    for name in ['player-first-width100-reversed', 'player-last-width100-reversed', 'zero-width', 'zero-height']:
        assert observed_fills[name]['hresult'] == '88760096' and observed_fills[name]['changedPixels'] == 0
    selection, sources = resources_from_pe()
    cases = []
    total_bitmaps = total_fills = 0
    for sequence_index, count, selected in case_specs:
        sequence = baseline['sequences'][sequence_index]
        parameters = {key: sequence[key] for key in ['seed', 'input', 'persistent', 'step', 'mode']}
        machine = HudMachine(selection, sources, selected, *parameters.values(), count)
        actual = machine.run()['frames']
        expected = list(expanded_frames(baseline, sequence, count))
        assert len(actual) == len(expected) == count
        for index, (observed, reference) in enumerate(zip(actual, expected, strict=True)):
            for key in ['time', 'select', 'attack']:
                assert observed[key] == reference[key], (sequence_index, index, key)
            assert observed['after'].keys() == reference['after'].keys()
            for key in baseline['frameFields']:
                assert observed['after'][key] == reference['after'][key], (sequence_index, index, key, observed['after'][key], reference['after'][key])
        total_bitmaps += machine.total_bitmap_calls
        total_fills += machine.total_fill_calls
        cases.append({'sequenceIndex': sequence_index, **parameters, 'executedPrefixLength': count,
            'prefixSha256': digest(json.dumps(sequence['frames'][:count], separators=(',', ':')).encode()),
            'initialHud': machine.initial_hud, 'frames': machine.hud_frames,
            'buttonConstructor': machine.button_constructor, 'countdownConstructor': machine.countdown_constructor,
            'constructorCalls': machine.constructor_calls})
        print(f'Observed sequence {sequence_index}: {count} unchanged original frames; {len(machine.hud_frames)} HUD frames retained', flush=True)
    return {'formatVersion': 1, 'sourceSha256': SOURCE_SHA256,
        'baselinePath': BASELINE.relative_to(ROOT).as_posix(), 'baselineSha256': digest(baseline_bytes),
        'oraclePath': ORACLE.relative_to(ROOT).as_posix(), 'oracleSha256': digest(ORACLE.read_bytes()),
        'method': 'Original combat loop with the previously skipped 00430F37..00431137 HP loop restored. Execute original 0042FC30 countdown, 0045A090 button and 00458E40 fill helpers. Original 00459EB0 button and 0045A7D0 digit constructors initialize their actual objects using inert original-dimension BMP identities. Bitmap crop updates execute original instructions. Replay the old release contract at the input device boundary. Compare every existing state, RNG, track, layer and sound field for the complete prefixes, retaining selected draw windows only.',
        'frameIndexBase': 0, 'selection': selection, 'resources': sources,
        'cachedAddresses': {name: f'{address:08X}' for name, (address, _) in CACHED.items()},
        'fillDeviceCrosscheck': {'path': FILL_EVIDENCE.relative_to(ROOT).as_posix(),
            'sha256': digest(fill_bytes), 'observations': 8,
            'meaning': 'Independent actual modern Windows offscreen 8-bit DirectDraw observations support exclusive positive-area rectangles and rejection of reversed/empty rectangles. The native helper fallback remains executed here; no rectangle normalization is introduced.',
            'reobserveCommand': 'powershell -File tests/tools/original/export-original-battle-hud-fill.ps1 -Check',
            'reobservedByThisTool': False},
        'buttonInputContract': {'releaseQuery': '00459A20', 'releaseQueryCallSite': '0045A186',
            'releaseReturn': 'The same boolean self.attack supplied by the original combat oracle; no forced button crop or frame.',
            'otherInputQueries': 'Original 004599B0/004599E0/00459B60 remain the old inert false-return contracts. Successful release returns immediately to the pressed crop path, so later queries are not issued.',
            'buttonObjectWords': ['x', 'y', 'width', 'frameHeight', 'bitmapObject', 'screenObject', 'transparent',
                'released', 'disabled', 'clipped', 'hovered', 'previousHovered', 'held'],
            'physicalInputLimit': 'Device-query replay, not an OS-level down/up or pointer-event replay. It models a release accepted by the original input boundary in this frame; it does not impose simultaneous held/hover states.'},
        'verification': {'matchedFrames': sum(case[1] for case in case_specs),
            'matchedFrameFields': baseline['frameFields'], 'matchedTopLevelFields': ['time', 'select', 'attack'],
            'retainedHudFrames': sum(len(case['frames']) for case in cases),
            'actualBitmapCalls': total_bitmaps, 'actualFillCalls': total_fills,
            'reverseFillRectsNormalized': False, 'reverseFillFallbackPixelCalls': 0},
        'codeRanges': [{'start': f'{start:08X}', 'endExclusive': f'{end:08X}',
            'bytesSha256': digest(pe_bytes(start, end - start))} for start, end in [
                (0x430f20, 0x43153d), (0x42fc30, 0x42fcf6), (0x433bf4, 0x4345f8),
                (0x459eb0, 0x459ed9), (0x459fc0, 0x45a2b1), (0x458b00, 0x458b1f),
                (0x458e40, 0x458ee5), (0x45a7d0, 0x45a95c)]],
        'cases': cases,
        'limits': ['Isolated original machine-code execution and device-call capture, not an original GUI or Win9x capture.',
            'Inert Blt succeeds for positive-area rectangles and fails for reversed or empty rectangles; this is an explicit device contract, not a physical DirectDraw observation. The actual original failure fallback executes and reversed rectangles issue no pixel calls.',
            'Selected draw windows are retained; all executed prefix frames still match the full old rule oracle.',
            'A release event supplies the same boolean as the old fixture; held and hover input are not claimed by these combat sequences.']}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    parser.add_argument('--sample', action='store_true', help='Only sequence 0; writes scratch evidence')
    args = parser.parse_args()
    result = export(CASES[:1] if args.sample else CASES)
    target = ROOT / 'output/audit25/hud-draws-sample.json' if args.sample else OUTPUT
    encoded = json.dumps(result, separators=(',', ':'), ensure_ascii=False).encode() + b'\n'
    if args.check:
        assert target.read_bytes() == encoded, 'Fresh original HUD execution differs from frozen evidence'
    else:
        target.write_bytes(encoded)
    print(json.dumps({'verified': True, 'check': args.check, 'sample': args.sample,
        'fixtureSha256': digest(encoded), **result['verification']}, ensure_ascii=False))
