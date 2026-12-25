"""Observe original combat damage strings, formatting, and GDI arguments.

Run isolated original x86 combat prefixes without the original GUI. Original
integer formatting, string assembly, font setup and text wrappers execute;
only OS GDI endpoints and the old oracle's unrelated device boundaries are
inert. Every old frame/state/RNG/track/layer/sound field must remain identical.
"""
import argparse
import copy
import hashlib
import importlib.util
import json
import re
import sys
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[3]
OUTPUT = ROOT / 'tests/fixtures/original-battle-damage-text.json'
BASELINE = ROOT / 'tests/fixtures/original-battle.json'
ORACLE = ROOT / 'tests/tools/original/original-battle-vectors.py'
DISASSEMBLY = ROOT / 'output/original-reference/original.disasm'
SOURCE_SHA256 = 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0'
SPEC = importlib.util.spec_from_file_location('original_battle_vectors', ORACLE)
original = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(original)

# All nine overlap transitions found in the existing 30-sequence oracle.
# Sequence 8 also covers initial impact and expiry; sequence 2 supplies the
# corresponding naturally occurring player damage boundaries.
CASES = [
    (8, 185, [0, *range(98, 103), *range(120, 126), *range(180, 185)]),
    (2, 244, [0, *range(179, 185), *range(239, 244)]),
    *[(sequence, frame + 3, list(range(frame - 1, frame + 3))) for sequence, frame in
      [(6, 560), (9, 112), (10, 112), (13, 559), (15, 111), (16, 111), (17, 111), (22, 491)]],
]
OBSERVED_FIELDS = {key: original.FRAME_FIELDS[key] for key in [
    'hp', 'enemyHp', 'playerDamage', 'enemyDamage', 'playerDamageFrames', 'enemyDamageFrames',
    'attackPhase', 'playerAttacking', 'enemyAttacking', 'godEffect', 'won', 'lost']}
DRAW_SITES = {0x431231: 'player', 0x4313ae: 'enemy'}
FORMAT_SITES = {0x43117f: 'player', 0x4312ff: 'enemy'}
IMPORTS = {
    0x46b058: (0x30000030, 'DeleteObject', 4),
    0x46b030: (0x30000040, 'CreateFontA', 56),
    0x46b054: (0x30000050, 'SelectObject', 8),
    0x46b03c: (0x30000060, 'SetBkMode', 8),
    0x46b038: (0x30000070, 'SetTextColor', 8),
    0x46b060: (0x30000080, 'TextOutA', 20),
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def pe_bytes(address, size):
    return original.PE.get_data(address - original.PE.OPTIONAL_HEADER.ImageBase, size)


def cstring(vm, address, limit=4096):
    result = bytearray()
    for offset in range(limit):
        byte = vm.mem_read(address + offset, 1)[0]
        if not byte:
            return bytes(result)
        result.append(byte)
    raise AssertionError(f'Unterminated string at {address:08X}')


class DamageTextMachine(original.BattleMachine):
    def __init__(self, selected, *args):
        self.selected_frames = set(selected)
        self.text_frames = []
        self.frame_draws = []
        self.frame_formats = []
        self.frame_fonts = []
        self.frame_animations = []
        self.pending_format = None
        self.pending_font = None
        self.pending_text = None
        self.fonts = {}
        self.order = 0
        self.total_text_calls = self.total_damage_calls = self.total_formats = 0
        self.total_font_calls = 0
        self.total_animation_calls = 0
        self.hud_before = None
        super().__init__(*args)
        for iat, (address, _, _) in IMPORTS.items():
            original.put(self.vm, iat, address)
        for address in [0x430f20, 0x45e47b, 0x45e4a8, *FORMAT_SITES, *DRAW_SITES,
                        *[row[0] for row in IMPORTS.values()]]:
            self.vm.hook_add(original.UC_HOOK_CODE, self.hook, begin=address, end=address)

    def hook(self, vm, address, size, data):
        if not self.active:
            return super().hook(vm, address, size, data)
        stack = vm.reg_read(original.UC_X86_REG_ESP)
        if address == 0x433c02:
            assert self.pending_format is None and self.pending_text is None and self.pending_font is None
            self.frame_draws = []
            self.frame_formats = []
            self.frame_fonts = []
            self.frame_animations = []
            self.order = 0
            self.hud_before = None
        elif address == 0x430f20:
            self.hud_before = self.snap(OBSERVED_FIELDS)
        elif address in [0x458550, 0x458570]:
            obj = vm.reg_read(original.UC_X86_REG_ECX)
            for name, (pointer, track) in self.tracks.items():
                if pointer == obj:
                    self.frame_animations.append({
                        'track': name, 'resource': track['resource'],
                        'frame': original.get(vm, obj + 0x1c),
                        'x': original.get(vm, obj + 0xc), 'y': original.get(vm, obj + 0x10),
                        'order': self.order, 'helper': f'{address:08X}',
                        'returnSite': f'{original.get(vm, stack, signed=False):08X}',
                    })
                    self.order += 1
                    self.total_animation_calls += 1
        elif address == 0x45e47b:
            return_site = original.get(vm, stack, signed=False)
            if return_site in FORMAT_SITES:
                assert self.pending_format is None
                self.pending_format = {
                    'side': FORMAT_SITES[return_site], 'value': original.get(vm, stack + 4),
                    'radix': original.get(vm, stack + 12), 'pointer': original.get(vm, stack + 8, signed=False),
                    'returnSite': f'{return_site:08X}', 'order': self.order,
                    'executedFormatterAddresses': ['0045E47B'],
                }
                self.order += 1
                self.total_formats += 1
            # Observe only: the real CRT formatter and its 0045E4A8 helper run.
        elif address == 0x45e4a8 and self.pending_format:
            self.pending_format['executedFormatterAddresses'].append('0045E4A8')
        elif address in FORMAT_SITES:
            assert self.pending_format and self.pending_format['returnSite'] == f'{address:08X}'
            row = self.pending_format
            formatted = cstring(vm, row.pop('pointer'))
            row.update(bytesHex=formatted.hex(), text=formatted.decode('ascii'),
                       returnedPointerMatches=vm.reg_read(original.UC_X86_REG_EAX) == original.get(vm, stack + 4, signed=False))
            assert row['radix'] == 10 and row['text'] == str(row['value']) and row['returnedPointerMatches']
            assert row['executedFormatterAddresses'] == ['0045E47B', '0045E4A8']
            self.frame_formats.append(row)
            self.pending_format = None
        elif address in DRAW_SITES:
            row = self.frame_draws[-1]
            assert row['returnSite'] == f'{address:08X}'
            row['stateAfterCall'] = self.snap(OBSERVED_FIELDS)
            assert row['stateAfterCall'] == row['stateAtCall']
        elif address == 0x458ba0:
            assert self.pending_font is None
            face = cstring(vm, original.get(vm, stack + 4, signed=False))
            self.pending_font = {
                'object': vm.reg_read(original.UC_X86_REG_ECX),
                'face': face.decode('gbk'), 'faceBytesHex': face.hex(),
                'width': original.get(vm, stack + 8), 'height': original.get(vm, stack + 12),
                'weight': original.get(vm, stack + 16),
                'returnSite': f'{original.get(vm, stack, signed=False):08X}', 'order': self.order,
            }
            self.order += 1
            # Execute the original wrapper through inert DeleteObject/CreateFontA.
            return
        elif address == 0x458bf0:
            # Execute the original SelectObject wrapper against the inert GDI API.
            return
        elif address == 0x458c90:
            assert self.pending_text is None
            return_site = original.get(vm, stack, signed=False)
            obj = vm.reg_read(original.UC_X86_REG_ECX)
            raw = cstring(vm, original.get(vm, stack + 16, signed=False))
            row = {
                'category': 'damage' if return_site in DRAW_SITES else 'text',
                'x': original.get(vm, stack + 4), 'y': original.get(vm, stack + 8),
                'color': original.get(vm, stack + 12, signed=False),
                'text': raw.decode('gbk'), 'bytesHex': raw.hex(),
                'returnSite': f'{return_site:08X}', 'order': self.order,
                'font': copy.deepcopy(self.fonts.get(obj)),
            }
            if return_site in DRAW_SITES:
                row['side'] = DRAW_SITES[return_site]
                row['stateAtCall'] = self.snap(OBSERVED_FIELDS)
                self.total_damage_calls += 1
            self.pending_text = row
            self.order += 1
            self.total_text_calls += 1
            # Execute the wrapper itself, including strlen and TextOutA arguments.
            return
        elif address in [row[0] for row in IMPORTS.values()]:
            name, argument_bytes = next((name, count) for pointer, name, count in IMPORTS.values() if pointer == address)
            if name == 'CreateFontA':
                assert self.pending_font is not None
                row = self.pending_font
                arguments = [original.get(vm, stack + 4 + i * 4) for i in range(13)]
                face = cstring(vm, original.get(vm, stack + 56, signed=False))
                assert arguments[0:2] == [row['height'], row['width']]
                assert arguments[4] == row['weight'] and face.hex() == row['faceBytesHex']
                row['createFontArguments'] = dict(zip([
                    'height', 'width', 'escapement', 'orientation', 'weight', 'italic', 'underline',
                    'strikeOut', 'charSet', 'outPrecision', 'clipPrecision', 'quality', 'pitchAndFamily'], arguments, strict=True))
                row['createFontReturnSite'] = f'{original.get(vm, stack, signed=False):08X}'
                obj = row.pop('object')
                self.fonts[obj] = copy.deepcopy(row)
                self.frame_fonts.append(copy.deepcopy(row))
                self.pending_font = None
                self.total_font_calls += 1
                self.ret(argument_bytes, 0x200f6000)
            elif name in ['SetBkMode', 'SetTextColor']:
                assert self.pending_text is not None
                key = 'backgroundMode' if name == 'SetBkMode' else 'color'
                value = original.get(vm, stack + 8, signed=False)
                self.pending_text.setdefault('gdi', {})[key] = value
                self.ret(argument_bytes, 1 if name == 'SetBkMode' else 0)
            elif name == 'TextOutA':
                assert self.pending_text is not None
                row = self.pending_text
                x, y = original.get(vm, stack + 8), original.get(vm, stack + 12)
                count = original.get(vm, stack + 20)
                raw = bytes(vm.mem_read(original.get(vm, stack + 16, signed=False), count))
                row['gdi'].update(x=x, y=y, byteCount=count, bytesHex=raw.hex(),
                                  returnSite=f'{original.get(vm, stack, signed=False):08X}')
                assert [x, y, raw.hex(), row['gdi']['color']] == [row['x'], row['y'], row['bytesHex'], row['color']]
                assert count == len(bytes.fromhex(row['bytesHex'])) and row['gdi']['backgroundMode'] == 1
                self.frame_draws.append(row)
                self.pending_text = None
                self.ret(argument_bytes, 1)
            else:
                self.ret(argument_bytes, 1 if name == 'DeleteObject' else 0)
            return
        super().hook(vm, address, size, data)
        if address in [0x4345c8, 0x4345f3]:
            frame = self.rows[-1]
            index = len(self.rows) - 1
            if index in self.selected_frames:
                assert self.hud_before is not None
                self.text_frames.append({
                    'index': index, 'time': frame['time'], 'select': frame['select'], 'attack': frame['attack'],
                    'before': copy.deepcopy(self.hud_before),
                    'draws': copy.deepcopy(self.frame_draws),
                    'formats': copy.deepcopy(self.frame_formats),
                    'fontCalls': copy.deepcopy(self.frame_fonts), 'after': copy.deepcopy(frame['after']),
                    'animations': copy.deepcopy(self.frame_animations),
                })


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


def checked_disassembly():
    instructions = []
    for index, line in enumerate(DISASSEMBLY.read_text(encoding='utf8').splitlines()):
        match = re.match(r'^\s+([0-9A-F]{8}):\s+((?:[0-9A-F]{2}\s+)+)(.*)$', line)
        if match:
            instructions.append({'address': match[1], 'sourceLine': index + 1,
                                 'bytes': re.sub(r'\s', '', match[2]).lower(), 'instruction': match[3].strip()})
        elif re.match(r'^\s+(?:[0-9A-F]{2}(?:\s+|$))+$', line) and instructions:
            instructions[-1]['bytes'] += re.sub(r'\s', '', line).lower()
    selected = []
    for address in [
        0x433ceb, 0x433da9, 0x431137, 0x431166, 0x43117a, 0x4311ff, 0x43122c, 0x43123b,
        0x4312b7, 0x4312e6, 0x4312fa, 0x43137f, 0x4313a9, 0x4313b8,
        0x432452, 0x42f30f, 0x42f31d, 0x431dc0, 0x431df0,
        0x458ba7, 0x458bd8, 0x458bde, 0x458bf8, 0x458c9a, 0x458ca9, 0x458cba, 0x458ccf,
        0x45e47b, 0x45e49b, 0x45e4a8, 0x45e4e6, 0x45e4ed, 0x45e4f5,
    ]:
        row = next(row for row in instructions if int(row['address'], 16) == address)
        assert pe_bytes(address, len(row['bytes']) // 2).hex() == row['bytes'], row
        selected.append({**row, 'peBytesMatch': True})
    return selected


def export(case_specs):
    assert digest(original.SOURCE.read_bytes()) == SOURCE_SHA256
    baseline_bytes = BASELINE.read_bytes()
    baseline = json.loads(baseline_bytes)
    assert baseline['sourceSha256'] == SOURCE_SHA256
    instructions = checked_disassembly()
    imports = []
    for iat, (_, expected_name, _) in IMPORTS.items():
        dll, entry = next((dll, entry) for dll in original.PE.DIRECTORY_ENTRY_IMPORT
                          for entry in dll.imports if entry.address == iat)
        assert entry.name.decode('ascii') == expected_name, (hex(iat), entry.name, expected_name)
        imports.append({'iat': f'{iat:08X}', 'library': dll.dll.decode('ascii'), 'name': expected_name})
    cases = []
    totals = {'actualTextCalls': 0, 'actualDamageCalls': 0, 'actualFormatCalls': 0,
              'actualFontCalls': 0, 'actualAnimationCalls': 0}
    for sequence_index, count, selected in case_specs:
        sequence = baseline['sequences'][sequence_index]
        parameters = {key: sequence[key] for key in ['seed', 'input', 'persistent', 'step', 'mode']}
        machine = DamageTextMachine(selected, *parameters.values(), count)
        actual = machine.run()['frames']
        expected = list(expanded_frames(baseline, sequence, count))
        assert len(actual) == len(expected) == count
        assert [row['index'] for row in machine.text_frames] == sorted(selected)
        for index, (observed, reference) in enumerate(zip(actual, expected, strict=True)):
            for key in ['time', 'select', 'attack']:
                assert observed[key] == reference[key], (sequence_index, index, key)
            assert observed['after'].keys() == reference['after'].keys()
            for key in baseline['frameFields']:
                assert observed['after'][key] == reference['after'][key], (sequence_index, index, key, observed['after'][key], reference['after'][key])
        for frame in machine.text_frames:
            assert [[row['track'], row['frame'], row['x'], row['y']] for row in frame['animations']] == frame['after']['layers']
        for key, value in zip(totals, [machine.total_text_calls, machine.total_damage_calls,
                                     machine.total_formats, machine.total_font_calls, machine.total_animation_calls], strict=True):
            totals[key] += value
        cases.append({'sequenceIndex': sequence_index, **parameters, 'executedPrefixLength': count,
                      'prefixSha256': digest(json.dumps(sequence['frames'][:count], separators=(',', ':')).encode()),
                      'frames': machine.text_frames})
        print(f'Observed sequence {sequence_index}: {count} original frames matched; {len(selected)} text frames retained', flush=True)
    return {
        'formatVersion': 1, 'sourceSha256': SOURCE_SHA256,
        'oraclePath': ORACLE.relative_to(ROOT).as_posix(), 'oracleSha256': digest(ORACLE.read_bytes()),
        'baselinePath': BASELINE.relative_to(ROOT).as_posix(), 'baselineSha256': digest(baseline_bytes),
        'method': 'Execute original combat loop and unmodified 0045E47B/0045E4A8 integer formatting plus original inline string concatenation. Execute original 00458BA0 font setup and 00458BF0 selection wrappers to inert GDI imports. Execute original 00458C90 text wrapper including byte strlen through inert SetBkMode/SetTextColor/TextOutA. Capture actual wrapper strings, final GDI arguments and font arguments. Preserve all unrelated old device/input boundaries and compare every original prefix frame field.',
        'frameIndexBase': 0, 'textEncoding': 'GBK',
        'orderMeaning': 'Per-frame monotonic order shared by observed formatting, font, text and animation entries. Every selected-frame animation entry matches the old layers list exactly; later draw order alone does not establish pixel overlap.',
        'damageSites': {f'{address:08X}': side for address, side in DRAW_SITES.items()},
        'formatSites': {f'{address:08X}': side for address, side in FORMAT_SITES.items()},
        'sourceImports': imports,
        'gdiContracts': {'DeleteObject': 'return TRUE', 'CreateFontA': 'return inert handle 0x200F6000',
                         'SelectObject': 'return NULL', 'SetBkMode': 'return TRANSPARENT',
                         'SetTextColor': 'return 0', 'TextOutA': 'return TRUE; no rasterization'},
        'verification': {'matchedFrames': sum(row[1] for row in case_specs),
                        'matchedFrameFields': baseline['frameFields'], 'matchedTopLevelFields': ['time', 'select', 'attack'],
                        'retainedFrames': sum(len(row['frames']) for row in cases),
                        'trackDeltaExpanded': True, 'layerNamesExpanded': True, **totals},
        'visualStudioEvidence': {'path': DISASSEMBLY.relative_to(ROOT).as_posix(),
                                 'sha256': digest(DISASSEMBLY.read_bytes()), 'instructions': instructions},
        'codeRanges': [{'start': f'{start:08X}', 'endExclusive': f'{end:08X}',
                        'bytesSha256': digest(pe_bytes(start, end - start))} for start, end in [
                            (0x431137, 0x431434), (0x42f1f0, 0x42f334), (0x431d00, 0x431e05),
                            (0x433bf4, 0x4345f8), (0x45e47b, 0x45e504),
                            (0x458ba0, 0x458bff), (0x458c90, 0x458cda)]],
        'cases': cases,
        'limits': ['Isolated original x86 execution and GDI-call observation, not an original GUI or original-Windows capture.',
                   'GDI imports are inert; original font names/attributes and bytes are observed, but glyph pixels and actual OS font matching are not measured.',
                   'All executed prefix frames match the old full state oracle; only selected text windows are retained.',
                   'The old HP bitmap skip and unrelated text/numeric device stubs are unchanged; this artifact establishes damage-string timing and submission arguments only.'],
    }


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    parser.add_argument('--sample', action='store_true', help='Execute only sequence 8 and write scratch evidence')
    args = parser.parse_args()
    result = export(CASES[:1] if args.sample else CASES)
    target = ROOT / 'output/audit26/damage-text-sample.json' if args.sample else OUTPUT
    encoded = json.dumps(result, ensure_ascii=False, separators=(',', ':')).encode('utf8') + b'\n'
    if args.check:
        assert target.read_bytes() == encoded, 'Fresh original damage-text execution differs from frozen evidence'
    else:
        target.write_bytes(encoded)
    print(json.dumps({'verified': True, 'check': args.check, 'sample': args.sample,
                      'fixtureSha256': digest(encoded), **result['verification']}), flush=True)
