"""Observe displayed attack/defense values before a real accepted attack.

Replay original equipped sequence 28/29 prefixes through the frozen audit27
observer. Capture the real numeric/font helper and button-release requests;
no original GUI, OS glyph rasterization, or gameplay state injection is used.
"""
import argparse
import copy
import hashlib
import importlib.util
import json
import sys
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[3]
OBSERVER = ROOT / 'tests/tools/original/export-original-battle-phase-draws.py'
BASELINE = ROOT / 'tests/fixtures/original-battle.json'
FROZEN = ROOT / 'tests/fixtures/original-battle-phase-draws.json'
OUTPUT = ROOT / 'tests/fixtures/original-battle-power-text.json'
PINS = {
    'observer': '836d044bb45ba9712deb5e7b168c30a27d6f5b3b27b654ced101c9dc2daeb5e4',
    'baseline': 'fcb57b1a1d54b99b6f9040ee91ed7c0a6dbb3c5f06ca640355856243fae6a0c2',
    'frozenFixture': '95c43aca0b629f5c3274fdb88c8c17637f258304e26e4b13dc21d30943d7fdd8',
    'source': 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0',
}


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


assert digest(OBSERVER.read_bytes()) == PINS['observer']
assert digest(BASELINE.read_bytes()) == PINS['baseline']
assert digest(FROZEN.read_bytes()) == PINS['frozenFixture']
SPEC = importlib.util.spec_from_file_location('frozen_phase_observer', OBSERVER)
observer = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(observer)
original = observer.original
assert digest(original.SOURCE.read_bytes()) == PINS['source']


class PowerMachine(observer.PhaseMachine):
    def __init__(self, *args):
        self.frame_font_requests = []
        super().__init__(*args)

    def hook(self, vm, address, size, data):
        if not self.active:
            return super().hook(vm, address, size, data)
        sp = vm.reg_read(original.UC_X86_REG_ESP)
        caller = original.get(vm, sp, signed=False)
        if address == 0x433c02:
            self.frame_font_requests = []
        if address == 0x458ba0 and self.record and not self.phase_initializing:
            face = observer.cstring(vm, original.get(vm, sp + 4, signed=False))
            self.frame_font_requests.append({'helper': '00458BA0', 'returnSite': f'{caller:08X}',
                'object': f'{vm.reg_read(original.UC_X86_REG_ECX):08X}', 'face': face.decode('gbk'),
                'faceBytesHex': face.hex(), 'width': original.get(vm, sp + 8),
                'height': original.get(vm, sp + 12), 'weight': original.get(vm, sp + 16),
                'orderBeforeNextDraw': self.draw_order})
        release = address == 0x459a20 and caller == 0x45a18b and self.record
        super().hook(vm, address, size, data)
        if release:
            self.input_queries[-1]['orderBeforeNextDraw'] = self.draw_order
        if address in [0x4345c8, 0x4345f3] and self.record:
            self.hud_frames[-1]['fontRequests'] = copy.deepcopy(self.frame_font_requests)


def export():
    baseline_bytes = BASELINE.read_bytes()
    baseline = json.loads(baseline_bytes)
    selection, resources = observer.hud.resources_from_pe()
    cases = []
    for sequence_index in [28, 29]:
        sequence = baseline['sequences'][sequence_index]
        count, chosen = 29, [26, 27, 28]
        parameters = {key: sequence[key] for key in ['seed', 'input', 'persistent', 'step', 'mode']}
        machine = PowerMachine(selection, resources, chosen, *parameters.values(), count)
        actual = machine.run()['frames']
        expected = list(observer.hud.expanded_frames(baseline, sequence, count))
        assert len(actual) == len(expected) == count
        for index, (observed, reference) in enumerate(zip(actual, expected, strict=True)):
            assert observed == reference, (sequence_index, index)
        frames = []
        for frame in machine.hud_frames:
            numbers = [draw for draw in frame['draws'] if draw['category'] == 'number']
            assert [draw['returnSite'] for draw in numbers][-2:] == ['00433E42', '00433E66']
            assert len(numbers) == (4 if frame['index'] == 28 else 2)
            if frame['index'] == 28:
                assert [draw['returnSite'] for draw in numbers][:2] == ['00431EA3', '00431EC7']
            assert all([draw['x'], draw['y'], draw['color']] == [478, 426 if i % 2 == 0 else 441, 255]
                       for i, draw in enumerate(numbers))
            main_fonts = [font for font in frame['fontRequests'] if font['returnSite'] == '00433E0F']
            assert len(main_fonts) == 1
            assert [main_fonts[0][key] for key in ['faceBytesHex', 'width', 'height', 'weight']] == ['cbcecce5', 0, 16, 700]
            frames.append({key: copy.deepcopy(frame[key]) for key in
                ['index', 'time', 'select', 'attack', 'after', 'inputQueries', 'buttonInvocations', 'fontRequests']})
            frames[-1]['draws'] = copy.deepcopy([draw for draw in frame['draws'] if draw['category'] in ['number', 'button']])
        before, accepted, following = frames
        assert not before['after']['playerAttacking']
        assert accepted['index'] == 27 and accepted['time'] == 2800 and accepted['attack'] and accepted['select'] is None
        assert accepted['after']['playerAttacking'] and accepted['after']['attackPhase'] == 0
        shown = [draw['value'] for draw in accepted['draws'] if draw['category'] == 'number']
        settled = [accepted['after'][key] for key in ['attackPower', 'defensePower']]
        assert shown == [9, 252] and shown != settled
        assert settled == ([14, 252] if sequence_index == 28 else [9, 403])
        calls = accepted['draws']
        button_order = next(draw['order'] for draw in calls if draw['category'] == 'button')
        assert all(draw['order'] < button_order for draw in calls if draw['category'] == 'number')
        assert any(query['returnSite'] == '0045A18B' and query['returned'] == 1 for query in accepted['inputQueries'])
        cases.append({'sequenceIndex': sequence_index, **parameters, 'executedPrefixLength': count,
            'prefixSha256': digest(json.dumps(sequence['frames'][:count], separators=(',', ':')).encode()),
            'acceptedFrameIndex': 27, 'shownPowersAtSubmission': shown, 'powersAfterAcceptedAttack': settled,
            'frames': frames})
        print(f'Original sequence {sequence_index}: all {count} prefix frames unchanged; drawn {shown}, after {settled}', flush=True)
    return {'formatVersion': 1, 'sourceSha256': PINS['source'],
        'baselinePath': BASELINE.relative_to(ROOT).as_posix(), 'baselineSha256': PINS['baseline'],
        'observerPath': OBSERVER.relative_to(ROOT).as_posix(), 'observerSha256': PINS['observer'],
        'frozenPhaseFixturePath': FROZEN.relative_to(ROOT).as_posix(), 'frozenPhaseFixtureSha256': PINS['frozenFixture'],
        'method': 'Original existing sequence 28/29 inputs, initialization, raw selection/attack clock stream and all gameplay/RNG/FLC/sound code unchanged. Observe actual 00458CE0 numeric helper arguments, 00458BA0 font requests, and the attack-button release boundary for frame26/27/28; compare every complete prefix frame to the old oracle.',
        'numericOrder': {'previewCalculationCall': '00433DB8', 'attackDrawCall': '00433E3D',
            'defenseDrawCall': '00433E61', 'buttonCall': '00433F0E', 'committedCalculationCall': '00434027',
            'followingFrameRepeatedDrawCalls': ['00431E9E', '00431EC2'],
            'meaning': 'The accepted frame draws preview values before the commit can change them. The following frame draws the committed pair inside the attack helper, then repeats the same pair in the main loop.'},
        'verification': {'matchedFrames': 58, 'matchedFrameFields': baseline['frameFields'],
            'matchedTopLevelFields': ['time', 'select', 'attack'], 'selectedFrames': 6,
            'acceptedAttackCasesWithDifferentSubmittedAndAfterValues': 2},
        'cases': cases,
        'limits': ['Only the two existing equipped sequence prefixes were executed. No arbitrary profile, state, phase, RNG, or expected value was injected.',
            'Numeric and font helper arguments are observed at their original entries. OS text APIs and historical GDI glyph rasterization are not executed or claimed.',
            'The following frame contains two identical numeric draws at each position. A renderer may coalesce these opaque same-value draws while preserving final pixels.']}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    result = export()
    encoded = json.dumps(result, ensure_ascii=False, separators=(',', ':')).encode() + b'\n'
    if args.check:
        assert OUTPUT.read_bytes() == encoded, 'Fresh original power text observations differ from frozen evidence'
    else:
        OUTPUT.write_bytes(encoded)
    print(json.dumps({'verified': True, 'check': args.check, 'sha256': digest(encoded), **result['verification']}, ensure_ascii=False))
