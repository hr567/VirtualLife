"""Export original Firebee fixed-buffer audio calls without running its GUI.

The x86 frame loop and Play/Stop/Release wrappers execute unchanged. Clock,
input, graphics, loading, reward animation, and COM device effects are isolated.
Every game field is checked against the pinned original fixture or a fresh
pinned-recorder control. Only key audio observations enter the compact fixture.

Run normally to write the fixture; --check re-executes every case and requires
byte-identical fixture output without rewriting it.
"""
import argparse
import ast
import hashlib
import json
import struct
import sys
from pathlib import Path

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[3]
DESTINATION = ROOT / 'tests/fixtures/original-firebee-audio.json'
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--check', action='store_true', help='re-execute and require byte-identical existing fixture')
args = parser.parse_args()
OLD_TOOL = ROOT / 'tests/tools/original/original-firebee-vectors.py'
OLD_FIXTURE = ROOT / 'tests/fixtures/original-firebee.json'
EXE = ROOT / 'research/original/N2Game.exe'
PINS = {
    OLD_TOOL: 'f05230934e99ef6d3ecb753c3f0ee561a2f38778a145791347ccdceced8e8805',
    OLD_FIXTURE: 'fc2bb56bb901ea2a2125f2a58c7965323b15103848c124a3d16d74e0817c5fc5',
    EXE: 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0',
}
for path, expected in PINS.items():
    assert hashlib.sha256(path.read_bytes()).hexdigest() == expected, path

# Import only the immutable recorder's definitions; never run its fixture writer.
source = OLD_TOOL.read_text(encoding='utf8')
tree = ast.parse(source)
definitions = [node for node in tree.body if not isinstance(node, ast.If)]
ns = {'__file__': str(OLD_TOOL), '__name__': 'frozen_firebee_recorder'}
exec(compile(ast.Module(body=definitions, type_ignores=[]), str(OLD_TOOL), 'exec'), ns)
frozen_sequence = ns['sequence']
globals().update({name: ns[name] for name in ['w32', 'i32', 'PE', 'FIELDS', 'STOP']})
from unicorn.x86_const import UC_X86_REG_ESP, UC_X86_REG_EIP, UC_X86_REG_EAX, UC_X86_REG_ECX

sequence_node = next(node for node in tree.body if isinstance(node, ast.FunctionDef) and node.name == 'sequence')
instrumented = ast.get_source_segment(source, sequence_node)
substitutions = [
    ('def sequence(seed,frames,initial=None):', 'def sequence(seed,frames,initial=None,probe=None):'),
    ('    def ret(args=0,value=0):', '    probe.bind(vm, objects, index)\n    def ret(args=0,value=0):'),
    ('    def hook(vm,address,size,_):', '    def hook(vm,address,size,_):\n        if probe.intercept(address): return'),
    ('            result.append(snapshot())\n            if index[0]+1==len(frames) or result[-1][\'finished\']:vm.emu_stop()',
     '            result.append(snapshot())\n            probe.frame(result[-1])\n            if not (probe.follow_exit and result[-1][\'finished\']) and (index[0]+1==len(frames) or result[-1][\'finished\']):vm.emu_stop()'),
    ("                    if obj==objects[0x4e6c3c+i*4]:drawing['sounds'].append(number)\n            ret(4)",
     "                    if obj==objects[0x4e6c3c+i*4]:drawing['sounds'].append(number)\n            # Execute actual Play wrapper; COM boundary is observed separately."),
]
for before, after in substitutions:
    assert instrumented.count(before) == 1, before
    instrumented = instrumented.replace(before, after)
exec(compile(instrumented, '<original-firebee-instrumented-sequence>', 'exec'), ns)


def hx(value):
    return f'0x{value:08X}'


def cstring(address):
    return PE.get_data(address - 0x400000, 128).split(b'\0')[0].decode('ascii')


class Probe:
    def __init__(self, frames, follow_exit=False):
        self.frames = frames
        self.follow_exit = follow_exit
        self.events = []
        self.frames_audio = []
        self.exit_started = False
        self.exit_returned = False
        self.module_returned = False
        self.active_wrapper = None
        self.reward_isolated = False

    def bind(self, vm, objects, index):
        self.vm, self.objects, self.index = vm, objects, index
        self.buffers = {}
        self.by_object = {}
        # Frozen graphics objects are left unchanged. Sound slots use fixed
        # wrapper objects and separately allocated inert IDirectSoundBuffers.
        vtable = 0x30000800
        for slot in range(25):
            w32(vm, vtable + 4 * slot, 0x30000100 + 0x10 * slot)
        for slot, number in enumerate([1, 2, 3, 4, 5, 6, 7, 9, 10, 11]):
            obj = objects[0x4E6C3C + 4 * slot]
            buffer = 0x200D0000 + 0x100 * slot
            path_pointer = struct.unpack('<I', PE.get_data(0x97F6C + 4 * slot, 4))[0]
            self.buffers[buffer] = {
                'number': number, 'slotAddress': hx(0x4E6C3C + 4 * slot),
                'object': hx(obj), 'buffer': hx(buffer), 'resource': cstring(path_pointer),
                'released': False, 'playCalls': 0, 'stopCalls': 0,
            }
            self.by_object[obj] = buffer
            w32(vm, obj, 0x200FF000)  # non-null device association, not dereferenced
            w32(vm, obj + 4, buffer)
            w32(vm, obj + 8, 0)
            w32(vm, buffer, vtable)
        w32(vm, 0x4A34B0, 1)  # Explicit controlled audio-enabled branch.

    def event(self, kind, **fields):
        index = self.index[0]
        row = {'kind': kind, 'frameIndex': index,
               'time': self.frames[index]['time'] if index >= 0 else 0, **fields}
        self.events.append(row)

    def ret(self, args=0, value=0):
        sp = self.vm.reg_read(UC_X86_REG_ESP)
        self.vm.reg_write(UC_X86_REG_EIP, i32(self.vm, sp) & 0xFFFFFFFF)
        self.vm.reg_write(UC_X86_REG_ESP, sp + 4 + args)
        self.vm.reg_write(UC_X86_REG_EAX, value)

    def intercept(self, address):
        vm = self.vm
        sp = vm.reg_read(UC_X86_REG_ESP)
        if address in [0x45A370, 0x45A3E0, 0x45A310, 0x45A420, 0x45A440]:
            obj = vm.reg_read(UC_X86_REG_ECX)
            assert obj in self.by_object, (hx(address), hx(obj))
            buffer = self.by_object[obj]
            names = {0x45A370: 'Play', 0x45A3E0: 'Stop', 0x45A310: 'Release',
                     0x45A420: 'ResetPosition', 0x45A440: 'IsFinished'}
            fields = {'method': names[address], 'address': hx(address),
                      'callerReturn': hx(i32(vm, sp)), 'object': hx(obj), 'buffer': hx(buffer),
                      'number': self.buffers[buffer]['number']}
            if address == 0x45A370:
                fields['loopArgument'] = i32(vm, sp + 4)
            self.event('wrapperEntry', **fields)
            # Critical: no return, branch rewrite, or register mutation here.
        elif 0x30000100 <= address < 0x30000290 and (address - 0x30000100) % 16 == 0:
            slot = (address - 0x30000100) // 16
            assert slot in [2, 12, 18], f'Unexpected COM method slot {slot}'
            buffer = i32(vm, sp + 4)
            state = self.buffers[buffer]
            assert not state['released'], state
            fields = {'method': {2: 'Release', 12: 'Play', 18: 'Stop'}[slot],
                      'vtableOffset': hx(slot * 4), 'callerReturn': hx(i32(vm, sp)),
                      'buffer': hx(buffer), 'number': state['number']}
            if slot == 12:
                fields['arguments'] = [i32(vm, sp + off) for off in [8, 12, 16]]
                state['playCalls'] += 1
            elif slot == 18:
                state['stopCalls'] += 1
            else:
                state['released'] = True
            self.event('comCall', **fields)
            self.ret(16 if slot == 12 else 4, 0)
            return True
        elif address == 0x446CDB:
            self.exit_started = True
            self.event('moduleCleanupCall', address=hx(address), target='0x00445BC0')
        elif address == 0x445CF0:
            assert self.follow_exit and not self.exit_started and not self.reward_isolated
            assert i32(vm, sp) == 0x446C81
            assert all(not state['released'] for state in self.buffers.values())
            assert all(i32(vm, obj + 4) == buffer for obj, buffer in self.by_object.items())
            self.reward_isolated = True
            self.event('isolatedRewardEntry', address=hx(address), callerReturn=hx(i32(vm, sp)),
                       arguments=[i32(vm, sp + off) for off in [4, 8, 12]],
                       allTenBuffersStillBound=True, releasedBufferCount=0)
            # Observe the real call boundary before module destruction. Reward
            # animation is outside this probe, so its duration is not inferred.
            self.ret()
            return True
        elif address == 0x446C81:
            assert self.reward_isolated and not self.exit_started
            self.event('isolatedRewardReturn', address=hx(address))
        elif address == 0x445BC0:
            assert self.exit_started and i32(vm, sp) == 0x446CE0
            self.event('moduleCleanupEntry', address=hx(address), callerReturn=hx(i32(vm, sp)))
        elif address == 0x446CE0:
            assert self.exit_started
            self.exit_returned = True
            assert all(state['released'] for state in self.buffers.values())
            for obj in self.by_object:
                assert i32(vm, obj) == 0 and i32(vm, obj + 4) == 0
            self.event('moduleCleanupReturn', address=hx(address), allTenBuffersReleased=True)
        elif address == 0x446D00:
            self.module_returned = True
            self.event('moduleReturn', address=hx(address), callerReturn=hx(i32(vm, sp)))
        elif self.exit_started and address in [0x4584F0, 0x458860, 0x45D754]:
            # Graphics destruction / allocator only. Sound destructor is real.
            self.ret()
            return True
        elif address == 0x457050:
            assert self.follow_exit
            self.event('isolatedDisplayFade', address=hx(address))
            self.ret(4)
            return True
        elif address == 0x456EB0:
            assert self.exit_returned
            self.ret(12)
            return True
        return False

    def frame(self, after):
        fixed = []
        for obj, buffer in self.by_object.items():
            assert i32(self.vm, obj + 4) == buffer
            fixed.append(dict(self.buffers[buffer],
                              actualWrapperDevice=hx(i32(self.vm, obj)),
                              actualWrapperBuffer=hx(i32(self.vm, obj + 4)),
                              actualWrapperPlayFlag=i32(self.vm, obj + 8)))
        self.frames_audio.append({
            'time': self.frames[self.index[0]]['time'], 'sounds': after['sounds'],
            'fixedBuffers': fixed,
            'eventCount': len(self.events),
        })


def canonical(value):
    return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(',', ':')).encode('utf8')


def digest(value):
    return hashlib.sha256(canonical(value)).hexdigest()


def count_methods(events, kind):
    return {method: sum(event['kind'] == kind and event.get('method') == method for event in events)
            for method in sorted({event['method'] for event in events if event['kind'] == kind})}


fixture = json.loads(OLD_FIXTURE.read_text(encoding='utf8'))
results = []
same_clock_frames = [{'time': 16, 'left': True, 'fire': fire} for fire in [True, False, True, False]]
same_clock_control = frozen_sequence(1, same_clock_frames)
same_clock_case = dict(same_clock_control, frames=[
    dict(frame, after=[frame['after'][name] for name in fixture['fields']])
    for frame in same_clock_control['frames']])
verification = {'oldFixtureFrameComparisons': 0, 'freshControlFrameComparisons': 0,
                'instrumentedFramesExecuted': 0, 'frozenRecorderControlFramesExecuted': len(same_clock_control['frames']),
                'comparedFieldValues': 0, 'comparedInputFrames': 0}
distinct_fixture_frames = set()
resource_map = None
case_specs = [
    ('event-empty-replay', 0, 4, False, [0, 1, 2, 3]),
    ('natural-failure-release', 80, None, True, [0, 1, 98, 99]),
    ('duplicate-index-shift-and-reward-release', 0, None, True, [27, 66, 67, 68, 1652]),
    ('equal-clock-independent-inputs', None, None, False, [0, 1, 2, 3]),
]
for name, case_index, limit, follow_exit, selected_indices in case_specs:
    case = fixture['cases'][case_index] if case_index is not None else same_clock_case
    old_frames = case['frames'][:limit]
    frames = [{key: value for key, value in frame.items() if key != 'after'} for frame in old_frames]
    probe = Probe(frames, follow_exit)
    observed = ns['sequence'](case['seed'], frames, case['initial'], probe)
    assert len(observed['frames']) == len(old_frames)
    matched_frames = 0
    matched_fields = 0
    actual_projection = []
    for i, (actual, expected) in enumerate(zip(observed['frames'], old_frames)):
        actual_input = {key: value for key, value in actual.items() if key != 'after'}
        expected_input = {key: value for key, value in expected.items() if key != 'after'}
        assert actual_input == expected_input, (case_index, i, 'input')
        verification['comparedInputFrames'] += 1
        actual_after = [actual['after'][field] for field in fixture['fields']]
        for j, field in enumerate(fixture['fields']):
            assert actual_after[j] == expected['after'][j], (case_index, i, field, actual_after[j], expected['after'][j])
            matched_fields += 1
        actual_projection.append(dict(actual_input, after=actual_after))
        matched_frames += 1
        if case_index is not None:
            distinct_fixture_frames.add((case_index, i))
    assert matched_frames == len(old_frames)
    verification['instrumentedFramesExecuted'] += len(observed['frames'])
    verification['comparedFieldValues'] += matched_fields
    verification['oldFixtureFrameComparisons' if case_index is not None else 'freshControlFrameComparisons'] += matched_frames
    if follow_exit:
        assert probe.exit_started and probe.exit_returned and probe.module_returned
        releases = [event for event in probe.events if event['kind'] == 'comCall' and event['method'] == 'Release']
        assert [event['number'] for event in releases] == [1, 2, 3, 4, 5, 6, 7, 9, 10, 11]
    else:
        calls = [event for event in probe.events if event['kind'] == 'comCall' and event['number'] == 4]
        assert [(event['time'], event['method']) for event in calls] == [(frames[0]['time'], 'Stop'), (frames[0]['time'], 'Play'), (frames[2]['time'], 'Stop'), (frames[2]['time'], 'Play')]
        assert len({event['buffer'] for event in calls}) == 1
        assert not any(state['released'] for state in probe.buffers.values())
    if name == 'duplicate-index-shift-and-reward-release':
        duplicates = [event for event in probe.events if event['kind'] == 'comCall' and event['frameIndex'] == 27]
        assert observed['frames'][27]['after']['sounds'] == [6, 6]
        assert [event['method'] for event in duplicates] == ['Stop', 'Play', 'Stop', 'Play']
        assert len({event['buffer'] for event in duplicates}) == 1 and {event['number'] for event in duplicates} == {6}
        shifted = [event for event in probe.events if event['kind'] == 'comCall' and event['frameIndex'] in [66, 67] and event['number'] == 6]
        assert observed['frames'][66]['after']['sounds'] == [4, 6] and observed['frames'][67]['after']['sounds'] == [6]
        assert len(shifted) == 4 and len({event['buffer'] for event in shifted}) == 1
        reward_index = next(i for i, event in enumerate(probe.events) if event['kind'] == 'isolatedRewardEntry')
        cleanup_index = next(i for i, event in enumerate(probe.events) if event['kind'] == 'moduleCleanupEntry')
        assert reward_index < cleanup_index and probe.events[reward_index]['allTenBuffersStillBound']

    # This exact full record is the scratch probe's case schema. Hash it before
    # selecting observations so lineage can compare every original state/event.
    full_record = {'fixtureCaseIndex': case_index, 'followNaturalExit': follow_exit,
                   'baseline': 'frozen fixture' if case_index is not None else 'fresh execution of pinned old recorder with four controlled inputs at 16ms',
                   'rewardAnimationIsolated': probe.reward_isolated,
                   'matchedFrames': len(old_frames), 'matchedFields': fixture['fields'],
                   'projectionExact': True, 'nativeFrames': observed['frames'],
                   'audioFrames': probe.frames_audio, 'events': probe.events,
                   'finalBuffers': list(probe.buffers.values())}
    identities = [{key: state[key] for key in ['number', 'slotAddress', 'object', 'buffer', 'resource']}
                  for state in probe.buffers.values()]
    if resource_map is None:
        resource_map = identities
    else:
        assert resource_map == identities

    selected = set(selected_indices)
    assert selected <= set(range(matched_frames))
    sampled = []
    for index in selected_indices:
        audio_frame = probe.frames_audio[index]
        after = observed['frames'][index]['after']
        sampled.append({
            'frameIndex': index, 'input': frames[index], 'time': audio_frame['time'],
            'sounds': audio_frame['sounds'],
            'finished': after['finished'], 'score': after['score'],
            'rngState': after['rngState'], 'rngDraws': after['rngDraws'],
            'eventCountThroughFrame': audio_frame['eventCount'],
            'buffers': [{key: state[key] for key in [
                'number', 'released', 'playCalls', 'stopCalls',
                'actualWrapperDevice', 'actualWrapperBuffer', 'actualWrapperPlayFlag']}
                for state in audio_frame['fixedBuffers']],
        })
    actual_projection_digest = digest({'seed': case['seed'], 'initial': case['initial'], 'frames': actual_projection})
    expected_projection_digest = digest({'seed': case['seed'], 'initial': case['initial'], 'frames': old_frames})
    assert actual_projection_digest == expected_projection_digest
    results.append({
        'name': name, 'fixtureCaseIndex': case_index, 'seed': case['seed'], 'initial': case['initial'],
        'baseline': full_record['baseline'], 'followNaturalExit': follow_exit,
        'rewardAnimationIsolated': probe.reward_isolated,
        'comparison': {'matchedFrames': matched_frames, 'matchedFieldValues': matched_fields,
                       'allFieldsExact': True, 'actualProjectionSha256': actual_projection_digest,
                       'expectedProjectionSha256': expected_projection_digest},
        'fullObservation': {'sha256': digest(full_record), 'audioFrames': len(probe.frames_audio),
                            'events': len(probe.events), 'wrapperCalls': count_methods(probe.events, 'wrapperEntry'),
                            'comCalls': count_methods(probe.events, 'comCall')},
        'selectedFrameIndices': selected_indices, 'sampledFrames': sampled,
        'events': [event for event in probe.events if event['frameIndex'] == -1 or event['frameIndex'] in selected],
        'releaseBufferOrder': [event['number'] for event in probe.events if event['kind'] == 'comCall' and event['method'] == 'Release'],
        'finalBuffers': [{key: state[key] for key in ['number', 'buffer', 'released', 'playCalls', 'stopCalls']}
                         for state in probe.buffers.values()],
    })
    print(f'{name}: {matched_frames} frames x {len(fixture["fields"])} fields exact ({matched_fields} field values); COM calls={sum(event["kind"] == "comCall" for event in probe.events)}; natural exit={follow_exit}', flush=True)

verification['distinctOldFixtureFrames'] = len(distinct_fixture_frames)
verification['totalNativeFrameExecutions'] = verification['instrumentedFramesExecuted'] + verification['frozenRecorderControlFramesExecuted']
verification['fields'] = fixture['fields']
verification['allComparisonsExact'] = True
output = {
    'schemaVersion': 1,
    'method': 'Original x86 Firebee full frame loop, actual Play/Stop/Release wrappers and natural exit; controlled success at inert COM boundary.',
    'limits': [
        'No original GUI, DirectSound device, PCM playback, physical output, cursor advance, or natural PCM-end observation.',
        'Original loading, clock/input, drawing, and unused graphics destruction remain isolated; resource identities are read from original PE pointer table.',
        'Reward entry is reached by the real caller before cleanup, then the reward helper returns immediately; this probe does not execute reward animation or measure its duration.',
        'The equal-time case supplies controlled key-query responses. It is a fresh old-recorder differential control, not an added or changed historical fixture or physical keyboard observation.',
        'COM returns S_OK and final Release reference count 0; no synthetic device time or completion is used.',
        'Fixed buffer persistence is demonstrated by absence of Stop/Release on empty event frames and actual release on natural module exit.',
        'Buffer/object addresses are deterministic harness allocations, not Windows heap addresses. Wrapper playFlag is not a physical device status query.',
    ],
    'pins': {str(path.relative_to(ROOT)).replace('\\', '/'): value for path, value in PINS.items()},
    'recorderSha256': hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
    'scratchProvenance': {'probeSha256': '7f39e673f278d35d132a4054025efdc19a6565f858e56347a54332f938b546fc',
                          'fullObservationFileSha256': 'ce780f125ec55734a9062d9ff8c1f9587f799c9d4291bae2dce9ae3df9523c29'},
    'instrumentedLoopSourceSha256': hashlib.sha256((instrumented + '\n').encode()).hexdigest(),
    'substitutionCount': len(substitutions),
    'codeRangeSha256': {f'{hx(start)}..{hx(end)}': hashlib.sha256(PE.get_data(start - 0x400000, end - start)).hexdigest()
                       for start, end in [(0x4458C0, 0x44592C), (0x445BC0, 0x445CE1), (0x445DF0, 0x446D01), (0x45A310, 0x45A46F)]},
    'verification': verification, 'resources': resource_map, 'cases': results,
}
for path, expected in PINS.items():
    assert hashlib.sha256(path.read_bytes()).hexdigest() == expected, path
encoded = (json.dumps(output, ensure_ascii=False, indent=2) + '\n').encode('utf8')
sha = hashlib.sha256(encoded).hexdigest()
if args.check:
    assert DESTINATION.exists(), f'Missing fixture: {DESTINATION}'
    existing = DESTINATION.read_bytes()
    assert existing == encoded, f'Fixture differs: existing={hashlib.sha256(existing).hexdigest()} recomputed={sha}'
    print(f'CHECK PASS: {DESTINATION.name}, SHA256={sha}; {json.dumps(verification, separators=(",", ":"))}', flush=True)
else:
    DESTINATION.write_bytes(encoded)
    print(f'Wrote {DESTINATION}: {len(encoded)} bytes; SHA256={sha}; {json.dumps(verification, separators=(",", ":"))}', flush=True)
