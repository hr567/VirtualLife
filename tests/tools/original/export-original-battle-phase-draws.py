"""Capture original Intro/Result submission boundaries without starting its GUI.

Original text constructors, tokenization, wrapping and crop helpers execute.
The GDI measurement boundary is explicitly deterministic and inert: this tool
proves requests and ordering, not historical GDI glyphs or measured line breaks.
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
OUTPUT = ROOT / 'tests/fixtures/original-battle-phase-draws.json'
BASELINE = ROOT / 'tests/fixtures/original-battle.json'
HUD_PATH = ROOT / 'tests/tools/original/export-original-battle-hud-draws.py'
SPEC = importlib.util.spec_from_file_location('phase_hud', HUD_PATH)
hud = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(hud)
original = hud.original
SOURCE_SHA256 = hud.SOURCE_SHA256
IMPORTS = {
    0x46b058: (0x30000100, 'DeleteObject', 4),
    0x46b030: (0x30000110, 'CreateFontA', 56),
    0x46b054: (0x30000120, 'SelectObject', 8),
    0x46b02c: (0x30000130, 'GetTextMetricsA', 8),
    0x46b050: (0x30000140, 'GetTextExtentPoint32A', 16),
    0x46b03c: (0x30000150, 'SetBkMode', 8),
    0x46b038: (0x30000160, 'SetTextColor', 8),
    0x46b060: (0x30000170, 'TextOutA', 20),
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def cstring(vm, address):
    raw = bytearray()
    for i in range(4096):
        byte = vm.mem_read(address + i, 1)[0]
        if byte == 0:
            return bytes(raw)
        raw.append(byte)
    raise AssertionError('Unterminated original string')


class PhaseMachine(hud.HudMachine):
    def __init__(self, selection, resources, selected, *args):
        self.phase_initializing = False
        self.intro_schedule = None
        self.intro_frames = []
        self.intro_index = -1
        self.text_loads = []
        self.current_text_load = None
        self.current_text_draw = None
        self.fonts = {}
        self.pending_font = None
        self.extra_categories = {}
        self.bonus_calls = []
        self.reward_first = None
        self.in_bonus = False
        self.capture_reward = False
        self.post_combat_events = []
        super().__init__(selection, resources, selected, *args)
        vm = self.vm
        for iat, (address, _, _) in IMPORTS.items():
            original.put(vm, iat, address)
        for address in [0x433922, 0x45b960, 0x458890, 0x45bcf5, 0x432fd6, 0x4330e2,
                        0x433645, 0x433673, 0x453830, 0x453910, 0x453b00, 0x4538a0,
                        0x45d754, 0x30000180, *[row[0] for row in IMPORTS.values()]]:
            vm.hook_add(original.UC_HOOK_CODE, self.hook, begin=address, end=address)
        manifest = json.loads((ROOT / 'framework/data/manifest.json').read_bytes())
        objects = {item['sha256']: item for item in manifest['objects']}

        def resource(address):
            path = original.PE.get_string_at_rva(address - 0x400000).decode('gbk').replace('\\', '/').lower().lstrip('./')
            return next(p for p in [path, 'install/' + path, 'cd/data/' + path, 'cd/' + path] if p in manifest['resources'])

        def attach(address, pointer, name, category):
            sha = manifest['resources'][name]['sha256']
            raw = (source_path(objects[sha]['path'])).read_bytes()
            assert digest(raw) == sha
            resources[name] = {'sourceSha256': sha, 'width': struct.unpack_from('<i', raw, 18)[0],
                               'height': struct.unpack_from('<i', raw, 22)[0]}
            self.bitmap(pointer, name)
            original.put(vm, address, pointer)
            self.extra_categories[name] = category

        background = original.get(vm, 0x4ba754, 1)
        for i, (address, table, category) in enumerate([(0x4ba578, 0x4801f8, 'background'), (0x4ba57c, 0x48021c, 'foreground')]):
            if category == 'foreground' and background >= 5:
                continue
            pointer = struct.unpack('<I', hud.pe_bytes(table + background * 4, 4))[0]
            attach(address, 0x200c6000 + i * 0x100, resource(pointer), category)
        # 0042F433 loads this path and 0042F45D stores its bitmap at 004BA5E0.
        # Keep the actual 0043437A loss-cross draw identifiable at the same
        # inert bitmap boundary as the other original-dimension BMP objects.
        cross_path = struct.unpack('<I', hud.pe_bytes(0x4831c0, 4))[0]
        attach(0x4ba5e0, 0x200c6200, resource(cross_path), 'cross')
        self.phase_initializing = True
        context = vm.context_save()
        vm.reg_write(original.UC_X86_REG_EAX, 0x200f5000)
        vm.reg_write(original.UC_X86_REG_EBX, 0)
        vm.emu_start(0x433922, 0x43397b, count=1000000)
        assert vm.reg_read(original.UC_X86_REG_EIP) == 0x43397b
        self.text_object = self.text_state()
        self.text_object['font'] = copy.deepcopy(self.fonts[original.get(vm, 0x200f5000)])
        vm.context_restore(context)
        self.phase_initializing = False
        # The old oracle aliases the enemy-name and talk objects. Give the inert
        # enemy-name boundary its own identity; no gameplay memory is changed.
        original.put(vm, self.stack + 0x1c, 0x200f5100)
        self.initial = self.snap(original.FRAME_FIELDS)

    def text_state(self):
        vm = self.vm
        obj = original.get(vm, 0x4ba610, signed=False)
        names = ['bitmap', 'x', 'y', 'scrollStep', 'backingHeight', 'width', 'viewportHeight',
                 'scrollY', 'cursorY', 'color', 'unused']
        return dict(zip(names, [original.get(vm, obj + i * 4) for i in range(11)], strict=True))

    def event(self, category, **row):
        if self.record:
            self.draws_observed.append({'category': category, 'order': self.draw_order, **row})
        self.draw_order += 1

    def observe_bitmap(self, vm):
        obj = vm.reg_read(original.UC_X86_REG_ECX)
        resource = self.bitmap_objects.get(obj)
        if obj == original.get(vm, 0x200f5000, signed=False):
            sp = vm.reg_read(original.UC_X86_REG_ESP)
            crop = [original.get(vm, obj + off) for off in [0x18, 0x1c, 0x20, 0x24]]
            self.event('talk', kind='bitmap', x=original.get(vm, sp + 4), y=original.get(vm, sp + 8),
                       crop=crop, width=crop[2] - crop[0], height=crop[3] - crop[1],
                       textLoadIndex=len(self.text_loads) - 1,
                       text=self.text_loads[-1]['text'] if self.text_loads else '',
                       textObject=self.text_state(), returnSite=f'{original.get(vm, sp, signed=False):08X}')
            return
        start = len(self.draws_observed)
        super().observe_bitmap(vm)
        if resource in self.extra_categories and len(self.draws_observed) > start:
            self.draws_observed[-1]['category'] = self.extra_categories[resource]

    def hook(self, vm, address, size, data):
        if not self.active:
            return super().hook(vm, address, size, data)
        sp = vm.reg_read(original.UC_X86_REG_ESP)
        obj = vm.reg_read(original.UC_X86_REG_ECX)
        caller = original.get(vm, sp, signed=False)
        if self.in_bonus:
            if address == 0x45d746:
                self.ret(value=0x200ce000)
                return
            if address == 0x453830:
                self.ret(value=obj)
                return
            if address == 0x453910:
                self.reward_initialization = {'before': original.get(vm, sp + 4), 'amount': original.get(vm, sp + 8),
                    'x': original.get(vm, sp + 12), 'y': original.get(vm, sp + 16),
                    'resourcePointers': [f'{original.get(vm, sp + i, signed=False):08X}' for i in [20, 24, 28]]}
                self.ret(28, 1)
                return
            if address == 0x453b00:
                self.event('bonusBoundary', helper='00453B00', returnSite=f'{caller:08X}',
                    meaning='Existing separately verified BonusAnimation device boundary; its pixels are not reobserved here')
                self.ret(value=0)
                return
            if address in [0x4538a0, 0x45d754]:
                self.ret()
                return
            if address == 0x433645:
                self.reward_first = {'time': self.clock, 'clockDeltaAfterFinalResult': 0,
                    'afterFrameIndex': len(self.rows) - 1, 'input': 'no additional input poll at this wrapper boundary',
                    'initialization': self.reward_initialization, 'draws': copy.deepcopy(self.draws_observed)}
                assert [row['category'] for row in self.reward_first['draws']] == ['background', 'bonusBoundary', 'submit']
            if address == 0x433673:
                self.in_bonus = False
        if self.phase_initializing:
            if address == 0x45d746:
                pointer = self.allocator
                self.allocator += 0x800
                self.ret(value=pointer)
                return
            if address == 0x458890:
                width, height = original.get(vm, sp + 8), original.get(vm, sp + 12)
                original.put(vm, obj, 0x20000000)
                original.put(vm, obj + 0xa8, 0x200cc000)
                original.put(vm, 0x200cc000, 0x200cc100)
                original.put(vm, 0x200cc100 + 0x74, 0x30000180)
                for off, value in [(4, width), (8, height), (0x18, 0), (0x1c, 0), (0x20, width), (0x24, height)]:
                    original.put(vm, obj + off, value)
                self.ret(16, 1)
                return
        if address == 0x30000180:
            assert original.get(vm, sp + 8) == 8
            self.ret(12, 0)
            return
        is_talk = obj == 0x200f5000
        if address == 0x458ba0 and self.phase_initializing:
            face = cstring(vm, original.get(vm, sp + 4, signed=False))
            self.pending_font = {'face': face.decode('gbk'), 'faceBytesHex': face.hex(),
                                 'width': original.get(vm, sp + 8), 'height': original.get(vm, sp + 12),
                                 'weight': original.get(vm, sp + 16), 'object': obj, 'returnSite': f'{caller:08X}'}
            return
        if address == 0x45bd90 and is_talk:
            return
        if address == 0x45bae0 and is_talk:
            raw = cstring(vm, original.get(vm, sp + 4, signed=False))
            assert self.current_text_load is None
            self.current_text_load = {'index': len(self.text_loads), 'time': self.clock,
                'frameIndex': self.intro_index if self.intro_schedule is not None else len(self.rows),
                'text': raw.decode('gbk'), 'bytesHex': raw.hex(), 'returnSite': f'{caller:08X}',
                'textObjectBefore': self.text_state(), 'font': copy.deepcopy(self.text_object['font']),
                'metricRequests': [], 'extentRequests': [], 'conditionalTextDraws': []}
            return
        if address == 0x45bcf5 and self.current_text_load is not None:
            self.current_text_load['textObjectAfter'] = self.text_state()
            self.text_loads.append(self.current_text_load)
            self.current_text_load = None
            return
        if address == 0x45ba70 and is_talk:
            return
        if address in [0x458bf0, 0x458c90] and self.current_text_load is not None:
            if address == 0x458c90:
                raw = cstring(vm, original.get(vm, sp + 16, signed=False))
                self.current_text_draw = {'x': original.get(vm, sp + 4), 'y': original.get(vm, sp + 8),
                    'color': original.get(vm, sp + 12, signed=False), 'text': raw.decode('gbk'),
                    'bytesHex': raw.hex(), 'returnSite': f'{caller:08X}'}
            return
        if address in [row[0] for row in IMPORTS.values()]:
            name, arguments = next((name, count) for pointer, name, count in IMPORTS.values() if pointer == address)
            if name == 'CreateFontA':
                row = self.pending_font
                assert row is not None
                row['createFontArguments'] = dict(zip(['height', 'width', 'escapement', 'orientation', 'weight',
                    'italic', 'underline', 'strikeOut', 'charSet', 'outPrecision', 'clipPrecision', 'quality', 'pitchAndFamily'],
                    [original.get(vm, sp + 4 + i * 4) for i in range(13)], strict=True))
                assert cstring(vm, original.get(vm, sp + 56, signed=False)).hex() == row['faceBytesHex']
                self.fonts[row.pop('object')] = row
                self.pending_font = None
            elif name == 'GetTextMetricsA':
                assert self.current_text_load is not None
                pointer = original.get(vm, sp + 8, signed=False)
                vm.mem_write(pointer, bytes(56))
                original.put(vm, pointer, 16)
                self.current_text_load['metricRequests'].append({'returnSite': f'{caller:08X}',
                    'api': name, 'returnedContract': {'tmHeight': 16, 'otherBytesZero': True}})
            elif name == 'GetTextExtentPoint32A':
                count = original.get(vm, sp + 12)
                raw = bytes(vm.mem_read(original.get(vm, sp + 8, signed=False), count))
                text = raw.decode('gbk')
                width = sum(8 if ord(c) < 128 else 16 for c in text)
                pointer = original.get(vm, sp + 16, signed=False)
                original.put(vm, pointer, width)
                original.put(vm, pointer + 4, 16)
                self.current_text_load['extentRequests'].append({'returnSite': f'{caller:08X}', 'api': name,
                    'byteCount': count, 'text': text, 'bytesHex': raw.hex(), 'returnedContract': {'cx': width, 'cy': 16}})
            elif name in ['SetBkMode', 'SetTextColor']:
                self.current_text_draw['backgroundMode' if name == 'SetBkMode' else 'gdiColor'] = original.get(vm, sp + 8, signed=False)
            elif name == 'TextOutA':
                count = original.get(vm, sp + 20)
                raw = bytes(vm.mem_read(original.get(vm, sp + 16, signed=False), count))
                row = self.current_text_draw
                assert [original.get(vm, sp + 8), original.get(vm, sp + 12), raw.hex()] == [row['x'], row['y'], row['bytesHex']]
                row.update(gdiReturnSite=f'{caller:08X}', byteCount=count)
                self.current_text_load['conditionalTextDraws'].append(row)
                self.current_text_draw = None
            self.ret(arguments, 0x200f6000 if name == 'CreateFontA' else 1)
            return
        if self.intro_schedule is not None:
            if address == 0x432fd6:
                self.intro_index += 1
                assert self.intro_index < len(self.intro_schedule), 'Intro failed to exit on supplied input/clock schedule'
                row = self.intro_schedule[self.intro_index]
                self.clock = row['time']
                self.record = True
                self.draws_observed = []
                self.draw_order = 0
            elif address in [0x459a20, 0x459b60]:
                expected = 0x433071 if address == 0x459a20 else 0x433082
                if caller == expected:
                    kind = 'mouse' if address == 0x459a20 else 'enter'
                    accepted = int(self.intro_schedule[self.intro_index]['input'] == kind)
                    self.event('inputQuery', helper=f'{address:08X}', kind=kind, returned=accepted, returnSite=f'{caller:08X}')
                    self.ret(16 if address == 0x459a20 else 4, accepted)
                    return
            elif address == 0x4330e2:
                self.intro_frames.append({'index': self.intro_index, 'time': self.clock,
                    'input': self.intro_schedule[self.intro_index]['input'],
                    'exitAccepted': bool(vm.reg_read(original.UC_X86_REG_ESI)),
                    'draws': copy.deepcopy(self.draws_observed), 'after': self.snap(original.FRAME_FIELDS),
                    'actorTracks': {name: [original.get(vm, obj + off) for off in [0x1c, 0x28, 0x30, 0xc, 0x10]]
                        for name, (obj, _) in self.tracks.items() if name in ['player0', 'enemy0']}})
        if address == 0x456c20:
            self.event('submit', returnSite=f'{caller:08X}', time=self.clock)
        if address == 0x458ce0:
            self.event('number', helper='00458CE0', x=original.get(vm, sp + 4), y=original.get(vm, sp + 8),
                       color=original.get(vm, sp + 12, signed=False), value=original.get(vm, sp + 16),
                       returnSite=f'{caller:08X}')
        if address == 0x458c90 and self.current_text_load is None:
            raw = cstring(vm, original.get(vm, sp + 16, signed=False))
            self.event('text', helper='00458C90', x=original.get(vm, sp + 4), y=original.get(vm, sp + 8),
                       color=original.get(vm, sp + 12, signed=False), text=raw.decode('gbk'), bytesHex=raw.hex(),
                       returnSite=f'{caller:08X}')
        if address == 0x433550:
            self.bonus_calls.append({'time': self.clock, 'afterFrameIndex': len(self.rows) - 1,
                'amount': original.get(vm, sp + 4), 'x': original.get(vm, sp + 8),
                'y': original.get(vm, sp + 12), 'kind': original.get(vm, sp + 16), 'returnSite': f'{caller:08X}'})
            if self.reward_first is None:
                self.bonuses.append([original.get(vm, sp + 16), original.get(vm, sp + 4)])
                self.in_bonus = True
                self.record = True
                self.draws_observed = []
                self.draw_order = 0
                return
        if len(self.rows) == self.max_frames - 1 and address in [0x456c20, 0x456eb0, 0x457100, 0x457050, 0x458ef0, 0x4347c9]:
            self.post_combat_events.append({'helper': f'{address:08X}', 'returnSite': f'{caller:08X}',
                'time': self.clock, 'object': f'{obj:08X}'})
        super().hook(vm, address, size, data)

    def run_intro(self, schedule):
        self.intro_schedule = schedule
        context = self.vm.context_save()
        try:
            self.call(0x432f10)
        except Exception as error:
            raise RuntimeError(f'Intro failure EIP={self.vm.reg_read(original.UC_X86_REG_EIP):08X} ECX={self.vm.reg_read(original.UC_X86_REG_ECX):08X} ESP={self.vm.reg_read(original.UC_X86_REG_ESP):08X}') from error
        assert self.intro_frames[-1]['exitAccepted'] and all(not row['exitAccepted'] for row in self.intro_frames[:-1])
        self.vm.context_restore(context)
        self.intro_schedule = None
        return self.intro_frames


def export(sample=False):
    assert digest(original.SOURCE.read_bytes()) == SOURCE_SHA256
    baseline_bytes = BASELINE.read_bytes()
    baseline = json.loads(baseline_bytes)
    selection, sources = hud.resources_from_pe()
    intro_cases = []
    common = baseline['sequences'][0]
    specs = [('timeout-equality-and-exit', 3, 0, False, [{'time': 1, 'input': 'none'}, {'time': 10000, 'input': 'none'}, {'time': 10001, 'input': 'none'}]),
             ('normal-enter', 3, 0, False, [{'time': 1, 'input': 'none'}, {'time': 1, 'input': 'enter'}]),
             ('normal-mouse', 3, 1, False, [{'time': 1, 'input': 'none'}, {'time': 1, 'input': 'mouse'}]),
             ('mastered-enter', 42, 0, True, [{'time': 1, 'input': 'none'}, {'time': 1, 'input': 'enter'}])]
    for name, seed, sex, mastered, schedule in specs:
        inp = copy.deepcopy(common['input'])
        inp['sex'] = sex
        per = original.persistent(9) if mastered else copy.deepcopy(common['persistent'])
        machine = PhaseMachine(selection, sources, [], seed, inp, per, 100, 'none', 1)
        frames = machine.run_intro(schedule)
        intro_cases.append({'name': name, 'seed': seed, 'input': inp, 'persistent': per,
            'initial': machine.initial, 'textObject': machine.text_object, 'frames': frames, 'textLoads': machine.text_loads})
        print(f'Observed Intro {name}: {len(frames)} submitted frames', flush=True)
    result_cases = []
    for sequence_index in ([0] if sample else [0, 3, 4, 6]):
        sequence = baseline['sequences'][sequence_index]
        expected = list(hud.expanded_frames(baseline, sequence, len(sequence['frames'])))
        onset = next(i for i, row in enumerate(expected) if row['after']['resultStarted'])
        selected = sorted({0, onset - 1, onset, onset + 1, len(expected) - 2, len(expected) - 1})
        parameters = {key: sequence[key] for key in ['seed', 'input', 'persistent', 'step', 'mode']}
        machine = PhaseMachine(selection, sources, selected, *parameters.values(), len(expected) + 1)
        result = machine.run()
        assert result == {key: sequence[key] if key != 'frames' else expected for key in ['frames', 'finished', 'bonuses', 'settled']}, sequence_index
        result_cases.append({'sequenceIndex': sequence_index, **parameters, 'executedPrefixLength': len(expected),
            'prefixSha256': digest(json.dumps(sequence['frames'], separators=(',', ':')).encode()),
            'textObject': machine.text_object, 'frames': machine.hud_frames, 'textLoads': machine.text_loads,
            'bonusCalls': machine.bonus_calls, 'firstReward': machine.reward_first,
            'postCombatEvents': machine.post_combat_events, 'finished': result['finished'], 'settled': result['settled']})
        print(f'Observed Result {sequence_index}: {len(expected)} unchanged original frames; {len(machine.hud_frames)} retained', flush=True)
    controlled_cases = []
    if not sample:
        sequence = baseline['sequences'][4]
        expected = list(hud.expanded_frames(baseline, sequence, len(sequence['frames'])))
        inp = copy.deepcopy(sequence['input'])
        inp['money'] = 0
        selected = [len(expected) - 2, len(expected) - 1]
        machine = PhaseMachine(selection, sources, selected, sequence['seed'], inp, sequence['persistent'],
                               sequence['step'], sequence['mode'], len(expected) + 1)
        result = machine.run()
        assert result['finished'] and len(result['frames']) == len(expected)
        for i, (actual, old) in enumerate(zip(result['frames'], expected, strict=True)):
            assert all(actual[key] == old[key] for key in ['time', 'select', 'attack']), i
            assert {k: v for k, v in actual['after'].items() if k != 'money'} == {k: v for k, v in old['after'].items() if k != 'money'}, i
        assert machine.bonus_calls == result['bonuses'] == [] and machine.reward_first is None
        controlled_cases.append({'name': 'zero-money-loss', 'basedOnSequenceIndex': 4,
            'control': 'Only initial input.money changes from 10000 to 0; this is a controlled initial-state case, not a natural browser route or injection of terminal phase/state.',
            'seed': sequence['seed'], 'input': inp, 'persistent': sequence['persistent'], 'step': sequence['step'], 'mode': sequence['mode'],
            'executedPrefixLength': len(expected), 'matchedOldFieldsExcept': ['money'], 'frames': machine.hud_frames,
            'textObject': machine.text_object, 'textLoads': machine.text_loads, 'bonusCalls': [], 'firstReward': None,
            'postCombatEvents': machine.post_combat_events, 'finished': result['finished'], 'settled': result['settled']})
        print(f'Observed controlled zero-money loss: {len(expected)} frames, no reward entry', flush=True)
    return {'formatVersion': 1, 'sourceSha256': SOURCE_SHA256,
        'baselinePath': BASELINE.relative_to(ROOT).as_posix(), 'baselineSha256': digest(baseline_bytes),
        'oraclePath': HUD_PATH.relative_to(ROOT).as_posix(), 'oracleSha256': digest(HUD_PATH.read_bytes()),
        'method': 'Execute actual original talk constructor callsite 00433922..0043397B, original Intro 00432F10, complete old combat prefixes, actual 0045BAE0 text tokenization/wrapping and 0045BA70 crop/draw. Only device and allocation boundaries are inert. All existing combat state/RNG/input/track/layer/sound and settlement fields are compared unchanged.',
        'textMeasurementContract': {'kind': 'inert deterministic helper-driving contract, not an OS observation',
            'tmHeight': 16, 'fullWidthAdvance': 16, 'asciiAdvance': 8,
            'meaning': 'The full input text, font request, viewport/crop and submission ordering are observed original requests. conditionalTextDraws depend on these explicit fake GDI metrics and are NOT historical line positions or glyph pixels. Approved WQY rendering must independently supply WQY metrics.'},
        'textLayoutAlgorithm': {'tokenization': 'GBK double-byte character, ASCII word or space; explicit newline resets x and advances y',
            'wrap': 'x + GetTextExtentPoint32A.cx > object.width; equality fits', 'lineHeight': 'GetTextMetricsA.tmHeight',
            'extraCharacterSpacing': 0, 'codeRanges': [{'start': f'{a:08X}', 'endExclusive': f'{b:08X}', 'bytesSha256': digest(hud.pe_bytes(a, b-a))}
                for a, b in [(0x433922, 0x43397b), (0x45ba70, 0x45baa9), (0x45bae0, 0x45bcf8), (0x432f10, 0x4330ee), (0x4342b0, 0x434660)]]},
        'selection': selection, 'resources': sources, 'introCases': intro_cases, 'resultCases': result_cases, 'controlledCases': controlled_cases,
        'verification': {'matchedFrames': sum(case['executedPrefixLength'] for case in result_cases),
            'matchedFrameFields': baseline['frameFields'], 'matchedTopLevelFields': ['time', 'select', 'attack'],
            'matchedSettlementFields': ['finished', 'bonuses', 'settled']},
        'limits': ['No original GUI, historical GDI, original font rasterization or screenshot is executed or claimed.',
            'The existing oracle starts combat after the Intro setup; Intro cases and original old-prefix result cases are separate executions.',
            'The first reward wrapper 00433550 executes through its first submit at the same native clock as the final Result. BonusAnimation constructor/initialization/draw remain inert separately verified boundaries; firstReward proves the background/bonus-boundary/submit sequence and absence of Result actors/talk, not bonus glyph pixels.']}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    parser.add_argument('--sample', action='store_true')
    args = parser.parse_args()
    result = export(args.sample)
    target = ROOT / 'output/audit27/phase-draws-sample.json' if args.sample else OUTPUT
    encoded = json.dumps(result, ensure_ascii=False, separators=(',', ':')).encode() + b'\n'
    if args.check:
        assert target.read_bytes() == encoded, 'Fresh native phase capture differs from frozen evidence'
    else:
        target.write_bytes(encoded)
    print(json.dumps({'verified': True, 'check': args.check, 'sha256': digest(encoded), **result['verification']}, ensure_ascii=False))
