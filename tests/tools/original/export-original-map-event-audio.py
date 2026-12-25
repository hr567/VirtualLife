"""Recompute original spirit-departure and birthday audio control-flow evidence.

Execute four spirit status schedules and five birthday clock/input schedules.
Actual game and sound wrappers run; graphics/resource loading, CRT allocation,
OS input/clock acquisition and device COM are controlled peripheral boundaries.
No original GUI, physical audio, browser, or output-directory dependency runs.
"""
import argparse
import hashlib
import importlib.util
import json
import sys
import wave
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / 'tools/resources'))
from source_paths import source_path
OUTPUT = ROOT / 'tests/fixtures/original-map-event-audio.json'
CATALOG = ROOT / 'framework/data/catalog/native-map-events.json'
PINS = {
    'research/original/N2Game.exe': 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0',
    'tests/tools/original/original-save-vectors.py': 'ad52aa177ba39cd1d10c56f1128cdeee056079d92e708a2c4ef2b3fdd0f9e107',
    'tests/tools/original/export-native-map-events.py': '9c68def2c61f8c0808b9a87f44827b7b054d0795f839f3b32b6eb081709adae5',
    'framework/tools/extraction/export-native-events.py': '8cf02d01b03262231fcad8f034624270e38ede58f69ca5199b559b06b3fa33ac',
    'assets/catalog/native-events.json': '18352768b198d55861eb22686e9e05074ee0d0edb24e50153071331b0e0d606a',
    'assets/catalog/native-map-events.json': '3994067d17cb7a9a041854a8cde7937101f9374ffa935638f830de30fd974071',
    'assets/catalog/maps.json': '943f74824357b164ea9d94404db61ea206016a82274614a4885bcd0481bb5154',
    'assets/manifest.json': '48b612582a918cb4e9962fed9a419e0c80d0ecec115ae344588a06d381da34a5',
}
LAST_PROBE = None


def digest(data):
    return hashlib.sha256(data).hexdigest()


def pin_sources():
    rows = []
    for name, expected in PINS.items():
        assert digest(source_path(name).read_bytes()) == expected, name
        rows.append({'path': name, 'sha256': expected})
    return rows


def load_observer():
    global old, o, UC_X86_REG_ECX
    spec = importlib.util.spec_from_file_location('map_event_audio_graphics', ROOT / 'tests/tools/original/export-native-map-events.py')
    old = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(old)  # Both this module and its Machine have main guards.
    o = old.o
    from unicorn.x86_const import UC_X86_REG_ECX


def media_sources(names):
    manifest = json.loads((ROOT / 'framework/data/manifest.json').read_text(encoding='utf8'))
    objects = {row['sha256']: row for row in manifest['objects']}
    rows = []
    for name in sorted(set(names)):
        expected = manifest['resources'][name]['sha256']
        obj = objects[expected]
        path = source_path(obj['path'])
        data = path.read_bytes()
        assert digest(data) == expected, name
        row = {'resource': name, 'path': path.relative_to(ROOT).as_posix(), 'sha256': expected,
               'bytes': len(data), 'media': obj['media']}
        if name.endswith('.wav'):
            with wave.open(str(path), 'rb') as audio:
                row['wave'] = {'frames': audio.getnframes(), 'rate': audio.getframerate(),
                               'channels': audio.getnchannels(), 'sampleBytes': audio.getsampwidth(),
                               'durationMs': audio.getnframes() * 1000 / audio.getframerate()}
        rows.append(row)
    return rows


def native_anchors():
    strings = []
    for kind, address, expected in [('birthdayMale', 0x479A10, 'install/bmp/jm01.bmp'),
                                    ('birthdayFemale', 0x479970, 'install/bmp/jm001.bmp'),
                                    ('birthdaySound', 0x479A20, 'install/wav/yy18.wav')]:
        raw = o.PE.get_string_at_rva(address - 0x400000)
        resource = old.resource(raw.decode('ascii'))
        assert resource == expected
        strings.append({'kind': kind, 'address': address, 'bytesHex': raw.hex(), 'resource': resource})
    instructions = []
    for kind, address, expected in [
        ('birthdayStrictTimeoutCompareAndJbe', 0x41BD02, '3db80b00007605'),
        ('birthdayTerminalStopCall', 0x41BD6C, 'e86fe60300'),
        ('birthdayReleaseCall', 0x41BD79, 'e892e50300'),
        ('isFinishedInvertAndBitZero', 0x45A45C, 'f6d025ff00000083e001'),
        ('keyboardBufferedPressBit', 0x459B79, 'f6801c02000080'),
    ]:
        raw = o.PE.get_data(address - 0x400000, len(expected) // 2)
        assert raw.hex() == expected, kind
        instructions.append({'kind': kind, 'address': address, 'bytesHex': raw.hex()})
    return {'strings': strings, 'instructions': instructions}


pin_sources()
load_observer()


class StatusProbe(old.Presentation):
    def __init__(self, enabled, statuses):
        self.enabled = enabled
        self.statuses = statuses[:]
        self.calls = []
        self.bindings = {}
        self.query_count = 0
        self.wait_entered = False
        self.last_status = None
        super().__init__()
        o.put(self.vm, 0x4A34B0, enabled)
        self.vtable = 0x200F2000
        for slot in range(25):
            o.put(self.vm, self.vtable + 4 * slot, 0x30000500 + slot * 16)

    def event(self, kind, **fields):
        self.calls.append({'kind': kind, 'at': self.clock,
                           'submittedFrames': len(self.frames), **fields})

    def hook(self, vm, address, size, data):
        if not getattr(self, 'active', False):
            return super().hook(vm, address, size, data)
        obj = vm.reg_read(UC_X86_REG_ECX)
        if address == 0x45A330:
            # Preserve the original recorder's resource binding and return
            # contract; provide only the inert device object it used to omit.
            super().hook(vm, address, size, data)
            buffer = 0x200F3000 + 0x100 * len(self.bindings)
            self.bindings[obj] = buffer
            o.put(vm, obj, 0x200FF000)
            o.put(vm, obj + 4, buffer)
            o.put(vm, obj + 8, 0)
            o.put(vm, buffer, self.vtable)
            self.event('load', object=obj, buffer=buffer, resource=self.audio[obj])
            return
        if address in [0x45A370, 0x45A3E0, 0x45A310, 0x45A440, 0x45A420]:
            assert obj in self.bindings, (hex(address), hex(obj))
            names = {0x45A370: 'Play', 0x45A3E0: 'Stop', 0x45A310: 'Release',
                     0x45A440: 'IsFinished', 0x45A420: 'ResetPosition'}
            self.event('wrapper', method=names[address], address=address,
                       object=obj, buffer=self.bindings[obj], resource=self.audio[obj])
            if address == 0x45A370:
                self.sounds.append({'at': self.clock, 'resource': self.audio[obj],
                                    'durationMs': old.duration_ms(self.audio[obj])})
            # No ret: execute the original wrapper, including its enabled
            # branch and (~status)&1 transformation.
            return
        if 0x30000500 <= address < 0x30000690 and (address - 0x30000500) % 16 == 0:
            slot = (address - 0x30000500) // 16
            assert slot in [2, 9, 12, 18], ('unexpected device method', slot)
            buffer = self.arg(0)
            assert buffer in self.bindings.values()
            fields = {'slot': slot, 'buffer': buffer,
                      'method': {2: 'Release', 9: 'GetStatus', 12: 'Play', 18: 'Stop'}[slot]}
            if slot == 9:
                assert self.query_count < len(self.statuses), 'unplanned status polling'
                status = self.statuses[self.query_count]
                self.query_count += 1
                self.last_status = status
                o.put(vm, self.arg(1), status)
                fields.update(status=status, query=self.query_count)
            elif slot == 12:
                fields['arguments'] = [self.arg(i) for i in [1, 2, 3]]
            self.event('COM', **fields)
            self.ret(8 if slot == 9 else 16 if slot == 12 else 4, value=0)
            return
        if address == 0x42014D:
            self.wait_entered = True
            self.event('waitEntry', address=address)
        elif address == 0x420165:
            self.event('waitComplete', address=address, lastStatus=self.last_status)
        elif address == 0x420182:
            self.event('departureDrawEntry', address=address, lastStatus=self.last_status)
            if self.enabled:
                assert self.last_status is not None and self.last_status & 1 == 0
        return super().hook(vm, address, size, data)


def run_spirit(name, enabled, statuses):
    global LAST_PROBE
    probe = StatusProbe(enabled, statuses)
    LAST_PROBE = probe
    for address, value, width in [(0x4B649E, 6, 2), (0x4B5160, 3, 4)]:
        o.put(probe.vm, address, value, width)
    ptr = 0x200E0000
    o.put(probe.vm, ptr + 8, 3, 2)
    o.put(probe.vm, ptr + 0xE, 1, 1)
    probe.call(0x41E540, this=ptr)
    probe.call(0x420030, this=ptr)
    actual = {'stage': 6, 'spirit': 3, 'facing': 3, 'resources': probe.resources,
              'sounds': probe.sounds, 'frames': probe.frames}
    expected = next(row for row in json.loads(CATALOG.read_text(encoding='utf8'))['leave']
                    if (row['stage'], row['spirit'], row['facing']) == (6, 3, 3))
    assert actual == expected, ('old catalog projection differs', name)
    statuses_observed = [row for row in probe.calls if row.get('method') == 'GetStatus']
    assert [row['status'] for row in statuses_observed] == (statuses if enabled else [])
    draws = [row for row in probe.calls if row['kind'] == 'departureDrawEntry']
    # 00420182 is the loop head, reached once for every departure frame.
    assert len(draws) == len(probe.frames) == 20
    assert [row['submittedFrames'] for row in draws] == list(range(20))
    if enabled:
        assert all(row['submittedFrames'] == draws[0]['submittedFrames'] for row in statuses_observed)
        assert statuses_observed[-1]['status'] & 1 == 0
        assert all(row['status'] & 1 for row in statuses_observed[:-1])
    else:
        assert not any(row['kind'] == 'COM' for row in probe.calls)
    return {'name': name, 'enabled': enabled, 'providedStatusSequence': statuses,
            'oldCatalogProjectionExact': True, 'oldFrameCount': len(probe.frames),
            'calls': probe.calls, 'projection': actual}


def definitions(old):
    o = old.o
    from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_ECX, UC_X86_REG_EIP, UC_X86_REG_ESP

    class BirthdayProbe(old.Presentation):
        def __init__(self, case):
            global LAST_PROBE
            self.case = case
            self.recording = False
            self.calls = []
            self.bindings = {}
            self.wrapper_stack = []
            self.key_stack = []
            self.clock_index = 0
            self.iteration = 0
            self.current_elapsed = None
            self.baseline = case['baseline']
            LAST_PROBE = self
            super().__init__()
            self.vtable = 0x200F2000
            for slot in range(25):
                o.put(self.vm, self.vtable + slot * 4, 0x30000500 + slot * 16)
            self.input_object = 0x200F8000
            o.put(self.vm, 0x4B640C, self.input_object)
            o.put(self.vm, 0x4A34B0, 1)
            o.put(self.vm, 0x4B649E, 2, 2)
            o.put(self.vm, 0x4B64A8, 5, 2)
            o.put(self.vm, 0x4B6498, case['sex'], 2)
            self.clock = self.baseline
            self.recording = True

        def event(self, kind, **fields):
            self.calls.append({'index': len(self.calls), 'kind': kind, 'at': self.clock,
                               'elapsedMs': self.clock - self.baseline,
                               'iteration': self.iteration, 'submittedFrames': len(self.frames), **fields})
            assert len(self.calls) < 1000, 'Bounded trace exceeded'

        def return_address(self):
            return o.get(self.vm, self.vm.reg_read(UC_X86_REG_ESP), signed=False)

        def hook(self, vm, address, size, data):
            if not self.recording:
                return super().hook(vm, address, size, data)
            obj = vm.reg_read(UC_X86_REG_ECX)
            if address == 0x41BA90:
                self.event('birthdayEntry', address=address)
            elif address == 0x41BCB5:
                self.iteration += 1
                assert self.iteration <= 8, 'Bounded loop exceeded'
                self.event('loopEntry', address=address)
            elif address == 0x41BD02:
                self.current_elapsed = vm.reg_read(UC_X86_REG_EAX)
                self.event('timeoutCompare', address=address, nativeElapsedMs=self.current_elapsed,
                           threshold=3000)
            elif address == 0x41BD09:
                self.event('timeoutFlagSet', address=address, nativeElapsedMs=self.current_elapsed)
            elif address == 0x41BD6A:
                self.event('exitBranch', address=address, nativeElapsedMs=self.current_elapsed)
            elif address == 0x41BDAB:
                self.event('birthdayReturn', address=address)

            if address == 0x45A300:
                self.event('soundConstructor', object=obj, address=address)
                return  # Execute the constructor; do not use Machine's stub.
            if address == 0x45A330:
                name = old.resource(o.cstring(vm, self.arg(1)).decode('ascii'))
                self.audio[obj] = name
                buffer = 0x200F3000 + 0x100 * len(self.bindings)
                self.bindings[obj] = buffer
                for offset, value in [(0, 0x200FF000), (4, buffer), (8, 0)]:
                    o.put(vm, obj + offset, value)
                o.put(vm, buffer, self.vtable)
                self.event('soundLoad', address=address, object=obj, buffer=buffer,
                           resource=name, controlledReturn=1)
                self.ret(8, value=1)
                return
            entries = {0x45A370: 'Play', 0x45A3E0: 'Stop', 0x45A310: 'Release'}
            exits = {0x45A3DD: 'Play', 0x45A3C1: 'Play', 0x45A412: 'Stop', 0x45A32E: 'Release'}
            if address in entries:
                assert obj in self.bindings, (hex(address), hex(obj))
                method = entries[address]
                self.wrapper_stack.append((method, obj))
                self.event('wrapperEntry', method=method, address=address, object=obj,
                           buffer=self.bindings[obj], callerReturn=self.return_address(),
                           argument=self.arg(0) if method == 'Play' else None)
                return  # Original Play/Stop/Release control flow executes.
            if address in exits:
                method, original_obj = self.wrapper_stack.pop()
                assert method == exits[address]
                self.event('wrapperReturn', method=method, address=address, object=original_obj,
                           eax=vm.reg_read(UC_X86_REG_EAX),
                           objectWords=[o.get(vm, original_obj + i * 4, signed=False) for i in range(3)])
                return
            if 0x30000500 <= address < 0x30000690 and (address - 0x30000500) % 16 == 0:
                slot = (address - 0x30000500) // 16
                assert slot in [2, 12, 18], ('Unexpected birthday device call', slot)
                buffer = self.arg(0)
                assert buffer in self.bindings.values()
                self.event('COM', slot=slot, method={2: 'Release', 12: 'Play', 18: 'Stop'}[slot],
                           buffer=buffer, arguments=[self.arg(i) for i in range(1, 4)] if slot == 12 else [],
                           controlledReturn=0)
                self.ret(16 if slot == 12 else 4, value=0)
                return
            if address == 0x45A440:
                raise AssertionError('Birthday unexpectedly polled audio completion')

            if address == 0x30000110:
                times = [self.baseline] + [self.baseline + value for value in self.case['elapsedReturns']]
                assert self.clock_index < len(times), 'Unplanned OS clock read'
                result = times[self.clock_index]
                self.clock_index += 1
                self.clock = result
                self.event('clockReturn', call=self.clock_index, value=result,
                           callerReturn=self.return_address())
                self.ret(value=result)
                return
            if address == 0x30000100:
                raise AssertionError('Unexpected Sleep in birthday loop')
            if address == 0x4597A0:
                event = self.case.get('inputByIteration', {}).get(str(self.iteration))
                count = 1 if event else 0
                o.put(vm, obj + 0x330, 1)
                o.put(vm, obj + 0x124, count)
                if event:
                    o.put(vm, obj + 0x228, event['scanCode'])
                    o.put(vm, obj + 0x22C, 0x80 if event['pressed'] else 0)
                self.event('inputAcquisition', address=address, object=obj, count=count,
                           injectedLastEvent=event, fieldOffsets={'enabled': 0x330, 'count': 0x124,
                                                                'eventCode': 0x228, 'eventData': 0x22C})
                self.ret()
                return
            if address == 0x459B60:
                key = self.arg(0)
                self.key_stack.append(key)
                self.event('keyQueryEntry', address=address, scanCode=key, callerReturn=self.return_address())
                return  # Execute the actual native buffered-key query.
            if address in [0x459B92, 0x459B97]:
                key = self.key_stack.pop()
                self.event('keyQueryReturn', address=address, scanCode=key,
                           result=vm.reg_read(UC_X86_REG_EAX) & 0xFF)
                return
            if address == 0x459A20:
                self.event('mouseRectangleQuery', address=address, rect=[self.arg(i) for i in range(4)],
                           controlledReturn=0)
                self.ret(16, value=0)
                return

            if address == 0x458830:
                self.event('pictureLoad', address=address, object=obj,
                           resource=old.resource(o.cstring(vm, self.arg(1)).decode('ascii')))
            elif address in [0x458C00, 0x458D90, 0x458C30, 0x458B20]:
                self.event('picturePrepare', address=address, object=obj)
            elif address == 0x410030:
                self.event('backgroundDraw', address=address, arguments=[self.arg(0), self.arg(1)])
            elif address == 0x30000120:
                self.event('notificationDraw', resource=self.objects[obj]['resource'], object=obj,
                           x=self.arg(0), y=self.arg(1), destination=self.arg(2))
            elif address == 0x459770:
                self.event('cursorDraw', address=address)
            elif address == 0x456C20:
                self.event('submitFrame', address=address, layers=self.layers.copy())
            elif address == 0x458860:
                self.event('pictureDestroy', address=address, object=obj)
            elif address == 0x45D754:
                self.event('free', address=address, pointer=self.arg(0))
            return super().hook(vm, address, size, data)

        def result(self):
            return {'case': self.case, 'calls': self.calls, 'resources': self.resources,
                    'frames': self.frames, 'clockReads': self.clock_index,
                    'finalEip': self.vm.reg_read(UC_X86_REG_EIP)}

    return BirthdayProbe


def validate_birthday(result):
    case, calls = result['case'], result['calls']
    select = lambda kind: [row for row in calls if row['kind'] == kind]
    assert result['finalEip'] == 0x30000FF0
    assert result['clockReads'] == len(case['elapsedReturns']) + 1
    assert len(result['frames']) == case['expectedFrames']
    assert [row['nativeElapsedMs'] for row in select('timeoutCompare')] == case['elapsedReturns']
    assert [row['nativeElapsedMs'] for row in select('timeoutFlagSet')] == [n for n in case['elapsedReturns'] if n > 3000]
    picture = 'install/bmp/jm001.bmp' if case['sex'] else 'install/bmp/jm01.bmp'
    assert [row['resource'] for row in select('pictureLoad')] == [picture]
    assert [row['resource'] for row in select('soundLoad')] == ['install/wav/yy18.wav']
    assert all(row['resource'] == picture and [row['x'], row['y']] == [195, 120] for row in select('notificationDraw'))
    assert [row['method'] for row in select('wrapperEntry')] == ['Play', 'Stop', 'Stop', 'Release']
    assert [row['method'] for row in select('wrapperReturn')] == ['Stop', 'Play', 'Stop', 'Release']
    assert [row['method'] for row in select('COM')] == ['Stop', 'Play', 'Stop', 'Release']
    assert next(row for row in select('COM') if row['method'] == 'Play')['arguments'] == [0, 0, 0]
    released = select('wrapperReturn')[-1]
    assert released['objectWords'][:2] == [0, 0]
    assert len(select('exitBranch')) == len(select('birthdayReturn')) == 1
    com_play = next(row['index'] for row in select('COM') if row['method'] == 'Play')
    draw_indices = [row['index'] for row in select('notificationDraw')]
    terminal_stop = [row['index'] for row in select('COM') if row['method'] == 'Stop'][-1]
    release = next(row['index'] for row in select('COM') if row['method'] == 'Release')
    assert com_play < min(draw_indices) <= max(draw_indices) < select('exitBranch')[0]['index'] < terminal_stop < release < select('pictureDestroy')[0]['index'] < select('birthdayReturn')[0]['index']
    for iteration in range(1, case['expectedFrames'] + 1):
        rows = [row for row in calls if row['iteration'] == iteration]
        order = [next(row['index'] for row in rows if row['kind'] == kind)
                 for kind in ['inputAcquisition', 'backgroundDraw', 'notificationDraw', 'cursorDraw', 'submitFrame', 'timeoutCompare', 'keyQueryEntry']]
        assert order == sorted(order)
    positive = [row for row in select('keyQueryReturn') if row['result']]
    if case['exitReason'] == 'escape-press':
        assert [(row['scanCode'], row['result']) for row in positive] == [(1, 1)]
        assert not select('timeoutFlagSet') and not select('mouseRectangleQuery')
    else:
        assert not positive
        assert [row['scanCode'] for row in select('keyQueryEntry')] == [0x1C, 0x39, 1] * case['expectedFrames']
        assert len(select('mouseRectangleQuery')) == case['expectedFrames']
        assert select('exitBranch')[0]['nativeElapsedMs'] == 3001
    result['validation'] = {'passed': True, 'exitReason': case['exitReason'], 'frames': len(result['frames']),
                            'comparisonSequence': case['elapsedReturns'], 'picture': picture,
                            'nativeKeyboardQueryExecuted': True, 'audioWrapperReturnsObserved': True}


BIRTHDAY_CASES = [{'name': 'timeout-2999-continues',
  'sex': 0,
  'baseline': 10000,
  'elapsedReturns': [2999, 3001],
  'expectedFrames': 2,
  'exitReason': 'timeout'},
 {'name': 'timeout-3000-continues',
  'sex': 1,
  'baseline': 20000,
  'elapsedReturns': [3000, 3001],
  'expectedFrames': 2,
  'exitReason': 'timeout'},
 {'name': 'timeout-3001-exits',
  'sex': 1,
  'baseline': 30000,
  'elapsedReturns': [3001],
  'expectedFrames': 1,
  'exitReason': 'timeout'},
 {'name': 'escape-press-250-exits',
  'sex': 1,
  'baseline': 40000,
  'elapsedReturns': [250],
  'expectedFrames': 1,
  'exitReason': 'escape-press',
  'inputByIteration': {'1': {'scanCode': 1, 'pressed': True}}},
 {'name': 'escape-release-250-does-not-exit',
  'sex': 1,
  'baseline': 50000,
  'elapsedReturns': [250, 3001],
  'expectedFrames': 2,
  'exitReason': 'timeout',
  'inputByIteration': {'1': {'scanCode': 1, 'pressed': False}}}]


def export():
    sources = pin_sources()
    anchors = native_anchors()
    old_spirit = json.loads(CATALOG.read_text(encoding='utf8'))
    target = next(row for row in old_spirit['leave'] if (row['stage'], row['spirit'], row['facing']) == (6, 3, 3))
    static_events = json.loads((ROOT / 'framework/data/catalog/native-events.json').read_text(encoding='utf8'))
    assert static_events['birthdaySound'] == 'install/wav/yy18.wav'
    names = [row['resource'] for row in target['resources'] + target['sounds']] + [row['resource'] for row in anchors['strings']]
    media = media_sources(names)
    spirit = [run_spirit('playing-eight-queries-then-finished', 1, [1] * 8 + [0]),
              run_spirit('playing-with-other-status-bits-then-stopped', 1, [3, 5, 0x101, 2]),
              run_spirit('already-finished', 1, [0]),
              run_spirit('device-disabled', 0, [])]
    probe_class = definitions(old)
    birthday = []
    for case in BIRTHDAY_CASES:
        probe = probe_class(case)
        probe.call(0x41BA90)
        row = probe.result()
        validate_birthday(row)
        assert not probe.wrapper_stack and not probe.key_stack
        birthday.append(row)
    assert pin_sources() == sources
    assert media_sources(names) == media
    return {
        'formatVersion': 1,
        'sourceSha256': PINS['research/original/N2Game.exe'],
        'producer': {'path': 'tests/tools/original/export-original-map-event-audio.py', 'sha256': digest(Path(__file__).read_bytes())},
        'sources': sources,
        'media': media,
        'nativeAnchors': anchors,
        'method': 'Execute four original 00420030 spirit-departure paths and five original 0041BA90 birthday paths. Actual sound wrappers execute; device COM values are controlled. All observed calls, supplied clock/input values, full frames and resource projections are retained. No output-directory evidence is read at recomputation time.',
        'isolation': {
            'originalBodies': ['00420030', '0041BA90', '0045A370', '0045A3E0', '0045A310', '0045A440', '00459B60'],
            'controlledBoundaries': ['Graphics blit/presentation submission and resources', 'CRT allocation',
                                     'OS clock and input acquisition', 'DirectSound COM success and GetStatus values'],
            'birthdayKeyboard': 'Input acquisition writes an original buffered event; 00459B60 checks the enabled/count/scan-code/0x80 fields itself.',
            'spiritConstructorAndLoad': 'Retain the historical isolated constructor/resource-loader boundary, then install inert device pointers for actual Play/Stop/IsFinished wrappers.',
            'deviceOutputMeasured': False,
            'preservedCompleteEventSequences': True,
            'normalization': 'Repository-relative source/media paths; environment and execution timestamps are excluded. No meaningful time, input, COM, frame or call event is removed.',
        },
        'spirit': {
            'entry': '00420030', 'initializationEntry': '0041E540',
            'preconditions': {'stage': 6, 'spirit': 3, 'facing': 3, 'active': True},
            'catalogProjection': {'path': 'assets/catalog/native-map-events.json', 'section': 'leave',
                                  'selector': {'stage': 6, 'spirit': 3, 'facing': 3},
                                  'completeProjectionSha256': digest(json.dumps(target, ensure_ascii=False, sort_keys=True, separators=(',', ':')).encode())},
            'cases': spirit,
        },
        'birthday': {
            'entry': '0041BA90',
            'preconditions': {'stage': 2, 'stageTurn': 5, 'soundEnabled': True},
            'staticCatalogAnchor': {'path': 'assets/catalog/native-events.json', 'field': 'birthdaySound',
                                    'value': static_events['birthdaySound'], 'isCompleteBirthdayTrajectory': False},
            'cases': birthday,
        },
        'verification': {'executedNativeCases': len(spirit) + len(birthday), 'spiritCases': len(spirit),
                         'birthdayCases': len(birthday), 'spiritFrames': sum(len(row['projection']['frames']) for row in spirit),
                         'birthdayFrames': sum(len(row['frames']) for row in birthday),
                         'deviceCOMCalls': sum(sum(call['kind'] == 'COM' for call in row['calls']) for row in spirit + birthday),
                         'allSourceAndMediaHashesUnchanged': True},
        'limits': [
            'Controlled peripheral values establish original control flow, not historic device latency or physical PCM output.',
            'These are presentation preconditions, not a naturally reached game save or browser input route.',
            'All four spirit projections reproduce the one selected complete old catalog row; other stage/spirit/facing combinations are not rerun.',
            'Disabled spirit sounds record the requested wrapper call only; disabled cases make no device COM calls.',
            'Birthday has no IsFinished query. User skip may Stop/Release before the WAV duration; the strict timeout is elapsed > 3000.',
            'Sparse controlled clock schedules do not establish the original real-time frame rate.',
            'The old birthday catalog is only a static resource anchor, not prior complete birthday execution evidence.',
        ],
    }


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true', help='Execute all nine cases and compare the complete deterministic fixture without writing it')
    args = parser.parse_args()
    try:
        result = export()
        encoded = json.dumps(result, ensure_ascii=False, separators=(',', ':')).encode() + b'\n'
        if args.check:
            assert OUTPUT.read_bytes() == encoded, 'Original map-event audio fixture differs'
        else:
            OUTPUT.write_bytes(encoded)
        print(json.dumps({'status': 'checked' if args.check else 'written',
                          'path': OUTPUT.relative_to(ROOT).as_posix(), 'sha256': digest(encoded),
                          'verification': result['verification']}, ensure_ascii=False))
    except BaseException:
        if LAST_PROBE is not None:
            print(json.dumps({'partialNativeTrace': LAST_PROBE.calls, 'partialFrames': LAST_PROBE.frames},
                             ensure_ascii=False), file=sys.stderr)
        raise
