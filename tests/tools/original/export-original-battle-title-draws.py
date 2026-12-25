"""Record actual original ordinary-battle title blits at phase boundaries.

This wraps the existing x86 combat oracle without changing its device stubs,
inputs, timing, or state. All existing oracle frame fields are checked before
publishing the newly observed calls. It never launches the original program.
"""

import argparse
import hashlib
import importlib.util
import json
from pathlib import Path


ROOT = Path(__file__).resolve().parents[3]
OUTPUT = ROOT / 'tests/fixtures/original-battle-title-draws.json'
BASELINE = ROOT / 'tests/fixtures/original-battle.json'
ORACLE = ROOT / 'tests/tools/original/original-battle-vectors.py'
SOURCE_SHA256 = 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0'
SPEC = importlib.util.spec_from_file_location('original_battle_vectors', ORACLE)
original = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(original)


def digest(data):
    return hashlib.sha256(data).hexdigest()


class TitleDrawMachine(original.BattleMachine):
    def __init__(self, *args):
        self.title_draws = []
        self.title_helpers = []
        self.title_frames = []
        self.before_phase = 0
        super().__init__(*args)
        for address in [0x42f340, 0x42f3a0]:
            self.vm.hook_add(original.UC_HOOK_CODE, self.hook, begin=address, end=address)

    def hook(self, vm, address, size, data):
        if not self.active:
            return super().hook(vm, address, size, data)
        if address == 0x433c02:
            self.title_draws = []
            self.title_helpers = []
            self.before_phase = original.get(vm, 0x4ba6f2, 2)
        elif address in [0x42f340, 0x42f3a0]:
            self.title_helpers.append(f'{address:08X}')
        elif address == 0x30000010:
            stack = vm.reg_read(original.UC_X86_REG_ESP)
            return_site = original.get(vm, stack, signed=False)
            if return_site in [0x42f38e, 0x42f3ee]:
                side, slot_base, x_base = ('player', 0x4ba4c8, 300) if return_site == 0x42f38e else ('enemy', 0x4ba6dc, 200)
                pointer = vm.reg_read(original.UC_X86_REG_EDI)
                assert (pointer - slot_base) % 4 == 0
                slot = (pointer - slot_base) // 4
                x, y = original.get(vm, stack + 4), original.get(vm, stack + 8)
                assert 0 <= slot < 4 and (x, y) == (x_base + 80 * slot, 100)
                self.title_draws.append({'side': side, 'slot': slot, 'x': x, 'y': y,
                                        'returnSite': f'{return_site:08X}'})
        super().hook(vm, address, size, data)
        if address in [0x4345c8, 0x4345f3]:
            frame = self.rows[-1]
            after = frame['after']
            masks = [0, 0]
            for draw in self.title_draws:
                masks[int(draw['side'] == 'enemy')] |= 1 << draw['slot']
            self.title_frames.append({
                'index': len(self.rows) - 1, 'time': frame['time'],
                'select': frame['select'], 'attack': frame['attack'],
                'phaseBefore': self.before_phase,
                **{key: after[key] for key in ['attackPhase', 'playerAttacking', 'enemyAttacking', 'rngState', 'rngDraws']},
                'drawnTitles': masks, 'helperCalls': self.title_helpers[:],
                'draws': self.title_draws[:],
            })


def expanded_frames(baseline, sequence, count):
    """Restore old delta tracks and numeric layer names, preserving every field."""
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
    source = original.SOURCE.read_bytes()
    assert digest(source) == SOURCE_SHA256
    baseline_bytes = BASELINE.read_bytes()
    baseline = json.loads(baseline_bytes)
    assert baseline['sourceSha256'] == SOURCE_SHA256
    pe = original.PE

    def code(address, size):
        return pe.get_data(address - pe.OPTIONAL_HEADER.ImageBase, size)

    for address in [0x42f38b, 0x42f3eb]:
        assert code(address, 3) == bytes.fromhex('ff5008')
    cases = []
    for sequence_index, count in [(0, 90), (3, 70)]:
        sequence = baseline['sequences'][sequence_index]
        parameters = {key: sequence[key] for key in ['seed', 'input', 'persistent', 'step', 'mode']}
        machine = TitleDrawMachine(*parameters.values(), count)
        actual = machine.run()['frames']
        expected = list(expanded_frames(baseline, sequence, count))
        assert len(actual) == len(expected) == len(machine.title_frames) == count
        for index, (observed, reference) in enumerate(zip(actual, expected, strict=True)):
            for key in ['time', 'select', 'attack']:
                assert observed[key] == reference[key], (sequence_index, index, key)
            assert observed['after'].keys() == reference['after'].keys(), (sequence_index, index, 'fields')
            for key in baseline['frameFields']:
                assert observed['after'][key] == reference['after'][key], (sequence_index, index, key)
        cases.append({'sequence': sequence_index, **parameters, 'frames': machine.title_frames})
    # Explicitly pin both helper entry/exit boundaries to observed calls.
    for case, index, before, after, masks, helpers in [
        (0, 43, 0, 1, [3, 0], ['0042F340']),
        (0, 80, 1, 2, [15, 0], ['0042F340']),
        (1, 43, 3, 4, [0, 0], []),
        (1, 54, 4, 0, [0, 15], ['0042F3A0']),
    ]:
        frame = cases[case]['frames'][index]
        assert [frame['phaseBefore'], frame['attackPhase'], frame['drawnTitles'], frame['helperCalls']] == [before, after, masks, helpers], frame
    return {
        'sourceSha256': SOURCE_SHA256,
        'oraclePath': ORACLE.relative_to(ROOT).as_posix(), 'oracleSha256': digest(ORACLE.read_bytes()),
        'baselinePath': BASELINE.relative_to(ROOT).as_posix(), 'baselineSha256': digest(baseline_bytes),
        'method': 'Original x86 BattleMachine combat loop; observe virtual bitmap blit stub before its unchanged return, distinguishing player/enemy by stack return address 0042F38E/0042F3EE and slot by EDI. Reset observations at 00433C02; snapshot after the existing frame hook at 004345C8/004345F3. Masks are actual draw calls, not inferred post-tick phase.',
        'frameIndexBase': 0, 'maskOrder': ['player', 'enemy'],
        'maskMeaning': 'bit i means title character slot i was drawn in this frame',
        'verification': {'matchedFrames': 160, 'matchedFrameFields': baseline['frameFields'],
                         'matchedTopLevelFields': ['time', 'select', 'attack'],
                         'trackDeltaExpanded': True, 'layerNamesExpanded': True},
        'codeRanges': [{'start': f'{start:08X}', 'endExclusive': f'{end:08X}',
                        'bytesSha256': digest(code(start, end - start))}
                       for start, end in [(0x42f340, 0x42f39f), (0x42f3a0, 0x42f3ff)]],
        'cases': cases,
    }


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true', help='re-execute and compare without writing')
    args = parser.parse_args()
    result = export()
    encoded = (json.dumps(result, ensure_ascii=False, separators=(',', ':')) + '\n').encode('utf8')
    if args.check:
        assert OUTPUT.read_bytes() == encoded, 'Original title draw fixture differs; review observed calls before regenerating'
    else:
        OUTPUT.write_bytes(encoded)
    print(json.dumps({'verified': True, 'frames': result['verification']['matchedFrames'],
                      'drawCalls': sum(len(frame['draws']) for case in result['cases'] for frame in case['frames']),
                      'fixtureSha256': digest(encoded), 'check': args.check}), flush=True)
