"""Observe original battle Play/Stop calls across equal GetTickCount frames.

The frozen phase observer executes the real attack-button body, card selection,
combat loop, FLC clocks and RNG. Only clock/input/device boundaries are supplied.
No original GUI or audible DirectSound rendering is started.
"""
import argparse
import copy
import hashlib
import importlib.util
import io
import json
import struct
import sys
import wave
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[3]
import sys
sys.path.insert(0, str(ROOT / 'tools/resources'))
from source_paths import source_path
OUTPUT = ROOT / 'tests/fixtures/original-battle-audio-calls.json'
PINS = {
    'baseline': ('tests/fixtures/original-battle.json', 'fcb57b1a1d54b99b6f9040ee91ed7c0a6dbb3c5f06ca640355856243fae6a0c2'),
    'phaseObserver': ('tests/tools/original/export-original-battle-phase-draws.py', '836d044bb45ba9712deb5e7b168c30a27d6f5b3b27b654ced101c9dc2daeb5e4'),
    'hudObserver': ('tests/tools/original/export-original-battle-hud-draws.py', '8c3191e2e8280b52b96e0fe92442fcfc076c60432723959b04b1646aed476570'),
    'battleOracle': ('tests/tools/original/original-battle-vectors.py', 'e6b6fa6861baf1decf534b1533122e59abcbacd85ad59606f4ac995e0fad6ed4'),
    'phaseFixture': ('tests/fixtures/original-battle-phase-draws.json', '95c43aca0b629f5c3274fdb88c8c17637f258304e26e4b13dc21d30943d7fdd8'),
}
SOURCE_SHA256 = 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0'
ELAPSED = [100] * 16 + [0] * 4


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


for path, expected in PINS.values():
    assert digest(source_path(path).read_bytes()) == expected, path
SPEC = importlib.util.spec_from_file_location('audio_phase_observer', ROOT / PINS['phaseObserver'][0])
observer = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(observer)
original = observer.original
assert digest(original.SOURCE.read_bytes()) == SOURCE_SHA256


class AudioMachine(observer.PhaseMachine):
    def __init__(self, *args):
        self.audio_calls = []
        self.device_queries = []
        self.event_order = 0
        super().__init__(*args)

    def hook(self, vm, address, size, data):
        if not self.active:
            return super().hook(vm, address, size, data)
        if address == 0x433c02:
            self.step = ELAPSED[len(self.rows)]
            self.event_order = 0
        sp = vm.reg_read(original.UC_X86_REG_ESP)
        caller = original.get(vm, sp, signed=False)
        obj = vm.reg_read(original.UC_X86_REG_ECX)
        if address in [0x45a370, 0x45a3e0]:
            name = self.sound_objects.get(obj)
            assert name is not None, f'Unmapped original sound object {obj:08X}'
            self.audio_calls.append({'frameIndex': len(self.rows), 'time': self.clock,
                'order': self.event_order, 'helper': f'{address:08X}',
                'returnSite': f'{caller:08X}', 'object': f'{obj:08X}', 'name': name,
                'operation': 'play' if address == 0x45a370 else 'stop',
                'looped': original.get(vm, sp + 4) if address == 0x45a370 else None})
            self.event_order += 1
        if address in [0x459a20, 0x4599b0, 0x4599e0, 0x459b60]:
            query = {'frameIndex': len(self.rows), 'time': self.clock,
                'order': self.event_order, 'helper': f'{address:08X}',
                'returnSite': f'{caller:08X}',
                'arguments': [original.get(vm, sp + offset) for offset in
                              ([4] if address == 0x459b60 else [4, 8, 12, 16])]}
            self.event_order += 1
            super().hook(vm, address, size, data)
            query['returned'] = vm.reg_read(original.UC_X86_REG_EAX)
            self.device_queries.append(query)
            return
        super().hook(vm, address, size, data)


def sound_resources():
    manifest = json.loads((ROOT / 'framework/data/manifest.json').read_bytes())
    objects = {item['sha256']: item for item in manifest['objects']}
    sources = {}
    for name, table in [('cooldownReady', 0x483204), ('card', 0x48320c),
                        ('showCards', 0x483210), ('combo2', 0x483170)]:
        pointer = struct.unpack('<I', observer.hud.pe_bytes(table, 4))[0]
        raw = original.PE.get_string_at_rva(pointer - 0x400000)
        path = raw.decode('gbk').replace('\\', '/').lower().lstrip('./')
        resource = next(path for path in [path, 'install/' + path, 'cd/data/' + path, 'cd/' + path]
                        if path in manifest['resources'])
        sha = manifest['resources'][resource]['sha256']
        data = (source_path(objects[sha]['path'])).read_bytes()
        assert digest(data) == sha
        with wave.open(io.BytesIO(data)) as wav:
            assert wav.getcomptype() == 'NONE'
            metadata = {'channels': wav.getnchannels(), 'sampleWidth': wav.getsampwidth(),
                'sampleRate': wav.getframerate(), 'sampleCount': wav.getnframes()}
        sources[name] = {'resource': resource, 'sourceSha256': sha,
            'pathTableAddress': f'{table:08X}', 'pathAddress': f'{pointer:08X}',
            'pathBytesHex': raw.hex(), 'pcm': metadata}
    return sources


def export():
    baseline = json.loads((ROOT / PINS['baseline'][0]).read_bytes())
    sequence = baseline['sequences'][0]
    selection, resources = observer.hud.resources_from_pe()
    machine = AudioMachine(selection, resources, range(20), sequence['seed'], sequence['input'],
        sequence['persistent'], 100, sequence['mode'], 20)
    actual = machine.run()['frames']
    expected = list(observer.hud.expanded_frames(baseline, sequence, 16))
    assert len(actual) == len(machine.hud_frames) == 20
    for index, (observed, reference) in enumerate(zip(actual[:16], expected, strict=True)):
        assert observed == reference, ('unchanged original prefix', index)
    assert [frame['time'] for frame in actual[15:]] == [1600] * 5
    assert actual[15]['after']['dealing'] == 0
    assert [frame['select'] for frame in actual[16:19]] == [0, 2, None]
    assert [frame['after']['sounds'] for frame in actual[15:]] == [
        ['cooldownReady'], ['cooldownReady', 'card'], ['cooldownReady', 'card'],
        ['cooldownReady', 'showCards'], ['combo2']]
    assert actual[19]['after']['soundStops'] == ['cooldownReady']
    sound_sources = sound_resources()
    frames = []
    for index, (frame, draw_frame) in enumerate(zip(actual, machine.hud_frames, strict=True)):
        assert frame['after'] == draw_frame['after']
        calls = [copy.deepcopy(call) for call in machine.audio_calls if call['frameIndex'] == index]
        queries = [query for query in machine.device_queries if query['frameIndex'] == index]
        assert [call['name'] for call in calls if call['operation'] == 'play'] == frame['after']['sounds']
        assert [call['name'] for call in calls if call['operation'] == 'stop'] == frame['after']['soundStops']
        for call in calls:
            call['resource'] = sound_sources[call['name']]['resource']
            site = int(call['returnSite'], 16) - 5
            raw = observer.hud.pe_bytes(site, 5)
            assert raw[0] == 0xe8 and site + 5 + struct.unpack('<i', raw[1:])[0] == int(call['helper'], 16)
            call['callSite'] = f'{site:08X}'
            call['instructionBytes'] = raw.hex()
        frames.append({'index': index, 'elapsedMs': ELAPSED[index], **copy.deepcopy(frame),
            'inputQueries': copy.deepcopy(queries), 'audioCalls': calls,
            'buttonInvocations': copy.deepcopy(draw_frame['buttonInvocations'])})
    assert any(q['returnSite'] == '0045A18B' and q['returned'] == 1 for q in frames[18]['inputQueries'])
    assert len(frames[18]['buttonInvocations']) == 1
    assert frames[18]['buttonInvocations'][0]['releaseRequested']
    assert frames[18]['buttonInvocations'][0]['afterWords'][7] == 1
    assert [call['returnSite'] for call in frames[19]['audioCalls']] == ['004314B2', '00431F53']
    return {'formatVersion': 1, 'sourceSha256': SOURCE_SHA256,
        'pins': {key: {'path': path, 'sha256': sha} for key, (path, sha) in PINS.items()},
        'method': 'Execute the original combat loop through the frozen PhaseMachine, including actual 0045A090 attack-button body and 00459EB0 constructor. The first 16 frames exactly reproduce old sequence 0. Keep its normal automatic card/release input driver, then supply four equal GetTickCount endpoints. Observe Play/Stop at the actual original call entries in execution order; verify their E8 instruction bytes. All 20 complete state/RNG/animation/input/sound records are retained.',
        'soundResources': sound_sources, 'frameFields': baseline['frameFields'],
        'case': {'sequenceIndex': 0, **{key: sequence[key] for key in ['seed', 'input', 'persistent', 'mode']},
            'elapsedMs': ELAPSED, 'matchedPrefixFrames': 16, 'executedFrames': 20,
            'prefixSha256': digest(json.dumps(sequence['frames'][:16], separators=(',', ':')).encode()),
            'buttonConstructor': machine.button_constructor, 'frames': frames},
        'verification': {'matchedCompleteBaselineFrames': 16, 'recordedCompleteFrames': 20,
            'sameClockFramesAfterPrefix': 4, 'realButtonReleaseAcceptedFrame': 18,
            'audioCalls': len(machine.audio_calls), 'inputQueries': len(machine.device_queries)},
        'limits': ['This is a controlled legal clock/input schedule, not a captured natural browser route. No gameplay state, RNG, selected card or expected outcome is injected.',
            'The actual attack-button body executes. Clock/input/device results are supplied at their existing boundaries. No original GUI or audible DirectSound rendering runs.',
            'Calls prove requested Play/Stop operations and resource identities. Historical audio device latency, mixing and waveform output are not measured.',
            'The inherited inert text metrics do not participate in this sound oracle and are not claimed as historical GDI measurements.']}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    result = export()
    encoded = json.dumps(result, ensure_ascii=False, separators=(',', ':')).encode() + b'\n'
    if args.check:
        assert OUTPUT.read_bytes() == encoded, 'Original battle audio-call fixture differs'
    else:
        OUTPUT.write_bytes(encoded)
    print(json.dumps({'status': 'checked' if args.check else 'written',
        'path': OUTPUT.relative_to(ROOT).as_posix(), 'sha256': digest(encoded),
        'verification': result['verification']}, ensure_ascii=False))
