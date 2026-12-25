"""Execute original light enter/leave bodies and real sound wrappers.

Graphics/resource/CRT and DirectSound device calls are controlled boundaries.
No GUI or physical audio is measured. Complete control-flow events are retained.
"""
import argparse
import hashlib
import importlib.util
import json
import sys
import wave
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = next(parent for parent in Path(__file__).resolve().parents
            if (parent / 'framework/data/manifest.json').is_file() and (parent / 'Cargo.toml').is_file())
sys.path.insert(0,str(ROOT / 'tools/resources'))
from source_paths import source_path
OUTPUT = ROOT / 'tests/fixtures/original-light-audio.json'
PINS = {
    'research/original/N2Game.exe': 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0',
    'tests/tools/original/original-save-vectors.py': 'ad52aa177ba39cd1d10c56f1128cdeee056079d92e708a2c4ef2b3fdd0f9e107',
    'tests/tools/original/export-native-map-events.py': '9c68def2c61f8c0808b9a87f44827b7b054d0795f839f3b32b6eb081709adae5',
    'assets/catalog/maps.json': '943f74824357b164ea9d94404db61ea206016a82274614a4885bcd0481bb5154',
    'assets/catalog/native-shell.json': 'c6c92c391a3ebd7c8bb5a6ae6b17fce6c67f00717ddcfc8662e64ebf1d66b431',
    'assets/manifest.json': '48b612582a918cb4e9962fed9a419e0c80d0ecec115ae344588a06d381da34a5',
}
ACTOR = 'cd/data/charani/m03/m03w1c.flc'
SOUND = 'install/wav/light.wav'
ENTRIES = {'enter': 0x419FA0, 'leave': 0x41A230}
EXECUTED_RANGES = [(0x419FA0, 0x41A226), (0x41A230, 0x41A491),
                   (0x45A300, 0x45A30D), (0x45A330, 0x45A369), (0x45A370, 0x45A413)]
LAST_PROBE = None
STARTED_CASES = 0
sha = lambda data: hashlib.sha256(data).hexdigest()


def pin_sources():
    rows = []
    for name, expected in PINS.items():
        actual = sha(source_path(name).read_bytes())
        assert actual == expected, (name, actual)
        rows.append({'path': name, 'sha256': actual})
    return rows


pin_sources()
spec = importlib.util.spec_from_file_location('light_graphics_boundaries', ROOT / 'tests/tools/original/export-native-map-events.py')
old = importlib.util.module_from_spec(spec)
spec.loader.exec_module(old)
o = old.o
from unicorn.x86_const import UC_X86_REG_ECX, UC_X86_REG_ESP


def media_sources():
    rows = []
    for resource in [ACTOR, 'install/ani/light01.flc', 'install/ani/light02.flc', SOUND]:
        expected = old.manifest['resources'][resource]['sha256']
        obj = old.objects[expected]
        filename = source_path(obj['path'])
        data = filename.read_bytes()
        assert sha(data) == expected
        row = {'resource': resource, 'path': obj['path'], 'bytes': len(data), 'sha256': expected, 'media': obj['media']}
        if resource.endswith('.wav'):
            with wave.open(str(filename), 'rb') as audio:
                row['wave'] = {'frames': audio.getnframes(), 'rate': audio.getframerate(),
                               'channels': audio.getnchannels(), 'sampleBytes': audio.getsampwidth(),
                               'durationMs': audio.getnframes() * 1000 / audio.getframerate()}
        rows.append(row)
    return rows


def anchors():
    rows = []
    for label, address, expected in [
        ('enterPlay0', 0x41A0DE, '6a008bcde889020400'),
        ('enterSleep100AndStop', 0x41A1F0, '6a64ff158cb046008bcde8e1010400'),
        ('leavePlay0', 0x41A397, '6a008bcfe8d0ff0300'),
        ('leaveStop', 0x41A465, 'e876ff0300'),
        ('playCallsInternalStop', 0x45A395, '8bcee844000000'),
        ('playNonLoopingCOM', 0x45A3C4, '8b106a006a006a0050ff5230'),
        ('stopCOM', 0x45A400, '8b0850ff5148'),
    ]:
        actual = o.PE.get_data(address - 0x400000, len(expected) // 2)
        assert actual.hex() == expected, (label, actual.hex())
        rows.append({'label': label, 'address': address, 'bytesHex': actual.hex()})
    for label, address, expected in [
        ('sound', 0x478C30, SOUND), ('enterLight', 0x478C40, 'install/ani/light01.flc'),
        ('leaveLight', 0x478C50, 'install/ani/light02.flc'),
    ]:
        raw = o.PE.get_string_at_rva(address - 0x400000)
        assert old.resource(raw.decode('ascii')) == expected
        rows.append({'label': label, 'address': address, 'bytesHex': raw.hex(), 'resource': expected})
    return rows


class LightProbe(old.Presentation):
    def __init__(self, mode):
        self.mode = mode
        self.calls = []
        self.wrapper_stack = []
        self.bindings = {}
        self.device_playing = {}
        self.executed = set()
        self.coverage = {}
        self.background = None
        super().__init__()
        o.put(self.vm, 0x4A34B0, 1)
        o.put(self.vm, 0x4B5160, 2)
        # Both entries consume a previously loaded drawable; no game-route claim.
        self.actor_pointer = o.get(self.vm, 0x4A4C18 + 2 * 4, signed=False)
        metadata = old.media(ACTOR)
        self.objects[self.actor_pointer] = {'resource': ACTOR, 'x': 220, 'y': 96,
                                          'width': metadata['width'], 'height': metadata['height'],
                                          'frameCount': metadata['frames']}
        for offset, value in [(0xC, 220), (0x10, 96), (0x1C, 0), (0x24, metadata['frames'])]:
            o.put(self.vm, self.actor_pointer + offset, value)
        self.device = 0x200F8000
        self.native_device = 0x200F8100
        self.vtable = 0x200F2000
        o.put(self.vm, 0x4B61B0, self.device)
        o.put(self.vm, self.device, self.native_device)
        for slot in range(25):
            o.put(self.vm, self.vtable + slot * 4, 0x30000500 + slot * 16)

    def event(self, kind, **fields):
        self.calls.append({'index': len(self.calls), 'kind': kind, 'atMs': self.clock,
                           'submittedFrames': len(self.frames), **fields})

    def return_address(self):
        return o.get(self.vm, self.vm.reg_read(UC_X86_REG_ESP), signed=False)

    def hook(self, vm, address, size, data):
        if not getattr(self, 'active', False):
            return super().hook(vm, address, size, data)
        self.last_address = address
        if any(start <= address < end for start, end in EXECUTED_RANGES):
            raw = bytes(vm.mem_read(address, size))
            assert raw == o.PE.get_data(address - 0x400000, size), ('executed instruction differs from PE', hex(address))
            if address not in self.coverage:
                self.coverage[address] = {'address': address, 'bytesHex': raw.hex(), 'count': 0}
            self.coverage[address]['count'] += 1
        while self.wrapper_stack and self.wrapper_stack[-1]['returnAddress'] == address:
            wrapper = self.wrapper_stack.pop()
            self.event('wrapperReturn', **wrapper)
        if address == ENTRIES[self.mode]:
            self.event('entry', address=address)
            return  # Override inherited 00419FA0 stub: execute the real body.
        obj = vm.reg_read(UC_X86_REG_ECX)
        methods = {0x45A300: 'Constructor', 0x45A330: 'Load', 0x45A370: 'Play',
                   0x45A3E0: 'Stop', 0x45A310: 'Release', 0x45A440: 'IsFinished', 0x45A420: 'ResetPosition'}
        if address in methods:
            method = methods[address]
            self.executed.add(address)
            record = {'method': method, 'address': address, 'object': obj,
                      'returnAddress': self.return_address(), 'nativeCallSite': self.return_address() - 5,
                      'buffer': self.bindings.get(obj)}
            if method == 'Load':
                record['resource'] = old.resource(o.cstring(vm, self.arg(1)).decode('ascii'))
                record['deviceObject'] = self.arg(0)
                self.audio[obj] = record['resource']
            elif method == 'Play':
                record['loopFlag'] = self.arg(0)
            self.event('wrapper', **record)
            self.wrapper_stack.append(record)
            return  # Execute all original wrapper branches/instructions.
        if address == 0x45D450:
            wrapper = self.wrapper_stack[-1]
            assert wrapper['method'] == 'Load'
            resource = old.resource(o.cstring(vm, self.arg(1)).decode('ascii'))
            assert resource == SOUND and self.arg(0) == self.native_device
            buffer = 0x200F3000 + 0x100 * len(self.bindings)
            self.bindings[wrapper['object']] = buffer
            self.device_playing[buffer] = False
            o.put(vm, buffer, self.vtable)
            self.event('controlledResourceFactory', address=address, object=wrapper['object'],
                       buffer=buffer, resource=resource, nativeDevice=self.arg(0), returnAddress=self.return_address())
            self.ret(value=buffer)  # Original 0045A330 stores this buffer itself.
            return
        if 0x30000500 <= address < 0x30000690 and (address - 0x30000500) % 16 == 0:
            slot = (address - 0x30000500) // 16
            assert slot in [12, 18], ('unexpected device method', slot)
            buffer = self.arg(0)
            assert buffer in self.bindings.values()
            fields = {'method': 'Play' if slot == 12 else 'Stop', 'slot': slot, 'buffer': buffer,
                      'returnAddress': self.return_address(), 'playingBefore': self.device_playing[buffer],
                      'nativeCallSite': self.return_address() - 3, 'returnedHRESULT': 0}
            if slot == 12:
                fields['arguments'] = [self.arg(i) for i in [1, 2, 3]]
                assert fields['arguments'] == [0, 0, 0]
            self.device_playing[buffer] = slot == 12
            fields['playingAfter'] = self.device_playing[buffer]
            self.event('controlledCOM', **fields)
            self.ret(16 if slot == 12 else 4, value=0)
            return
        if address == 0x45B4C0:
            self.background = {'object': obj, 'destination': self.arg(0)}
            self.event('controlledMapBlit', address=address, **self.background)
            self.ret(4)
            return
        if address == 0x456DD0:
            self.event('controlledPaletteCopy', address=address, lightObject=self.arg(0),
                       first=self.arg(1), last=self.arg(2))
            self.ret(12)
            return
        if address == 0x4582D0:
            super().hook(vm, address, size, data)
            self.event('controlledAnimationLoad', address=address, object=obj, resource=self.objects[obj])
            return
        if address in [0x458550, 0x458570]:
            super().hook(vm, address, size, data)
            self.event('controlledDraw', address=address, object=obj, layer=self.layers[-1])
            return
        if address == 0x456C20:
            frame = {'index': len(self.frames), 'atMs': self.clock,
                     'background': self.background, 'layers': self.layers}
            self.frames.append(frame)
            self.layers = []
            self.event('controlledSubmit', address=address, frameIndex=frame['index'])
            self.ret()
            return
        if address == 0x30000100:
            delay = self.arg(0)
            self.event('Sleep', address=0x46B08C, returnAddress=self.return_address(), delayMs=delay)
            self.clock += delay
            self.ret(4)
            return
        if address in [0x30000110, 0x459B60, 0x459A20, 0x458D90]:
            raise AssertionError(('unexpected clock/input acquisition', hex(address)))
        if address == 0x4584F0:
            self.event('controlledAnimationDestroy', address=address, object=obj)
        return super().hook(vm, address, size, data)

    def result(self):
        assert not self.wrapper_stack, self.wrapper_stack
        self.event('entryReturn', address=ENTRIES[self.mode], actorX=o.get(self.vm, self.actor_pointer + 0xC),
                   actorY=o.get(self.vm, self.actor_pointer + 0x10))
        return {'mode': self.mode, 'entry': ENTRIES[self.mode], 'soundEnabled': True,
                'preloadedActor': {'resource': ACTOR, 'facing': 2, 'object': self.actor_pointer, 'frame': 0},
                'calls': self.calls, 'frames': self.frames, 'loadedResources': self.resources,
                'soundBindings': [{'object': obj, 'buffer': buffer, 'resource': self.audio[obj],
                                   'controlledDevicePlayingAfterReturn': self.device_playing[buffer]}
                                  for obj, buffer in self.bindings.items()],
                'executedSoundWrapperEntries': sorted(self.executed),
                'executedNativeInstructions': [self.coverage[address] for address in sorted(self.coverage)],
                'explicitSleepTotalMs': self.clock}


def validate(row):
    enter = row['mode'] == 'enter'
    calls, frames = row['calls'], row['frames']
    wrappers = [event for event in calls if event['kind'] == 'wrapper']
    assert [event['method'] for event in wrappers] == ['Constructor', 'Load', 'Play', 'Stop', 'Stop']
    assert [event['method'] for event in calls if event['kind'] == 'controlledCOM'] == ['Stop', 'Play', 'Stop']
    play = next(event for event in wrappers if event['method'] == 'Play')
    stops = [event for event in wrappers if event['method'] == 'Stop']
    assert play['returnAddress'] == (0x41A0E7 if enter else 0x41A3A0) and play['loopFlag'] == 0
    assert stops[0]['returnAddress'] == 0x45A39C
    assert stops[1]['returnAddress'] == (0x41A1FF if enter else 0x41A46A)
    assert len(row['soundBindings']) == 1 and not row['soundBindings'][0]['controlledDevicePlayingAfterReturn']
    coverage = {instruction['address']: instruction for instruction in row['executedNativeInstructions']}
    for address in [0x45A304, 0x45A35D, 0x45A3CD, 0x41A225 if enter else 0x41A490]:
        assert coverage[address]['count'] == 1, hex(address)
    assert coverage[0x45A403]['count'] == 2
    assert len(frames) == (34 if enter else 33)
    light = 'install/ani/light01.flc' if enter else 'install/ani/light02.flc'
    assert [layer['frame'] for frame in frames for layer in frame['layers'] if layer['resource'] == light] == list(range(32))
    catalog = json.loads((ROOT / 'framework/data/catalog/native-shell.json').read_text(encoding='utf8'))['light']
    assert catalog['sound'] == SOUND
    assert row['loadedResources'] == [{key: catalog[row['mode']][key]
                                      for key in ['resource', 'x', 'y', 'width', 'height', 'frameCount']}]
    palette = [event for event in calls if event['kind'] == 'controlledPaletteCopy']
    assert len(palette) == 1 and palette[0]['first'] == catalog[row['mode']]['paletteRange']['first'] == 202
    assert palette[0]['last'] == catalog[row['mode']]['paletteRange']['last'] == 254
    assert len(frames[0]['layers']) == (0 if enter else 1)
    actor_frames = [layer for frame in frames for layer in frame['layers'] if layer['resource'] == ACTOR]
    y, velocity = (-200, 32) if enter else (96, 8)
    expected_y = [] if enter else [96]
    for index in range(32):
        expected_y.append(y)
        if enter:
            y, velocity = min(96, y + velocity), max(8, velocity - 1)
        elif index > 6:
            y, velocity = max(-200, y - velocity), min(32, velocity + 1)
    if enter:
        expected_y.append(96)
    assert [layer['y'] for layer in actor_frames] == expected_y
    assert all(layer['x'] == 220 and layer['frame'] == 0 for layer in actor_frames)
    sleeps = [event for event in calls if event['kind'] == 'Sleep']
    assert [event['delayMs'] for event in sleeps] == ([100] if enter else [])
    assert row['explicitSleepTotalMs'] == (100 if enter else 0)
    if enter:
        assert sleeps[0]['submittedFrames'] == 34 and sleeps[0]['returnAddress'] == 0x41A1F8
        assert stops[1]['atMs'] == 100
    else:
        assert stops[1]['atMs'] == 0
    assert stops[1]['submittedFrames'] == len(frames)
    assert calls[-1]['actorX'] == 220 and calls[-1]['actorY'] == 96


def export():
    global LAST_PROBE, STARTED_CASES
    sources, media, native_anchors = pin_sources(), media_sources(), anchors()
    cases = []
    for mode in ENTRIES:
        probe = LightProbe(mode)
        LAST_PROBE = probe
        STARTED_CASES += 1
        probe.call(ENTRIES[mode])
        row = probe.result()
        validate(row)
        cases.append(row)
    assert pin_sources() == sources and media_sources() == media
    return {'formatVersion': 1, 'sourceSha256': PINS['research/original/N2Game.exe'],
            'producer': {'path': Path(__file__).relative_to(ROOT).as_posix(), 'sha256': sha(Path(__file__).read_bytes())},
            'sources': sources, 'media': media, 'nativeAnchors': native_anchors,
            'method': __doc__, 'cases': cases,
            'boundaries': {
                'originalBodies': ['00419FA0', '0041A230', '0045A300', '0045A330', '0045A370', '0045A3E0'],
                'controlledResourceFactory': '0045D450 returns one inert DirectSound buffer; original Load wrapper stores it.',
                'controlledDeviceCOM': 'vtable slot18 Stop and slot12 Play return HRESULT 0; state is only a controlled device model, not physical playback.',
                'graphics': ['004582D0 resource loader using verified media metadata', '004585A0 explicit frame set',
                             '00458550/00458570 record layers', '00456C20 record submissions',
                             '0045B4C0 record map blit', '00456DD0 record palette range',
                             '00458760 animation mode boundary', '004584F0 animation cleanup'],
                'osSleep': 'IAT 0046B08C increments explicit controlled time and records the original return address.',
                'crt': 'Original-save-vectors deterministic allocation and no-op free boundaries.',
                'executedInstructionCoverage': 'Every executed opcode in the two light bodies and constructor/load/Play/Stop wrapper ranges is byte-checked against the PE and retained with execution count.',
                'deviceOutputMeasured': False, 'originalGUIExecuted': False,
                'preconditionsArePublicGameRoute': False,
            },
            'verification': {'executedNativeCases': 2, 'enterFrames': len(cases[0]['frames']),
                             'leaveFrames': len(cases[1]['frames']), 'directPlayRequests': 2,
                             'terminalStopRequests': 2, 'internalStopBeforePlay': 2, 'deviceCOMCalls': 6,
                             'soundReleaseCalls': 0, 'statusQueries': 0, 'inputQueries': 0,
                             'enterExplicitSleepMs': cases[0]['explicitSleepTotalMs'],
                             'leaveExplicitSleepMs': cases[1]['explicitSleepTotalMs'],
                             'executedInstructionEvents': sum(sum(ins['count'] for ins in case['executedNativeInstructions']) for case in cases),
                             'executedInstructionBytesMatchPE': True,
                             'staticLightResourcePaletteProjectionMatches': True,
                             'allSourceAndMediaHashesUnchanged': True},
            'limits': ['Controlled graphics calls consume zero time; Sleep totals are not real total rendering or PCM duration.',
                       'Existing actor drawable is an explicit precondition, not proof of a naturally reached save or character-resource selection.',
                       'Normal enabled-device paths only; disabled/error/exception cases are not executed.',
                       'No complete map pixels, physical device cursor, waveform, original GUI or browser are measured.',
                       'Normal paths have no sound Release call; no synthetic cleanup is added to the native trace.',
                       'The static light catalog is a resource/palette/media anchor, not a prior complete execution trace.']}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    parser.add_argument('--output', type=Path, default=OUTPUT)
    args = parser.parse_args()
    try:
        result = export()
        encoded = json.dumps(result, ensure_ascii=False, separators=(',', ':')).encode() + b'\n'
        if args.check:
            assert args.output.read_bytes() == encoded, 'Original light audio fixture differs'
        else:
            assert not args.output.exists(), 'Refusing to replace an existing fixture; use --check'
            args.output.parent.mkdir(parents=True, exist_ok=True)
            args.output.write_bytes(encoded)
        print(json.dumps({'status': 'checked' if args.check else 'written',
                          'path': args.output.as_posix(), 'sha256': sha(encoded),
                          'verification': result['verification']}, ensure_ascii=False))
    except BaseException:
        if LAST_PROBE is not None:
            print(json.dumps({'startedNativeCases': STARTED_CASES, 'partialNativeTrace': LAST_PROBE.calls, 'partialFrames': LAST_PROBE.frames},
                             ensure_ascii=False), file=sys.stderr)
        raise
