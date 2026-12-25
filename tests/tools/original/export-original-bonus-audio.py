"""Observe original bonus counter sound calls through real DirectSound wrappers.

The numeric/RNG baseline is frozen independently. The original update, numeric
rendering, rewind, Stop and Play wrapper instructions all execute; only the
clock, device/input/drawing and three DirectSound COM methods are isolated.
No original GUI or historical mixer waveform is claimed.
"""
import argparse
import hashlib
import json
import struct
import sys
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[3]
import sys
sys.path.insert(0, str(ROOT / 'tools/resources'))
from source_paths import source_path
sys.path.insert(0, str(ROOT / 'research/tools/python-packages'))
import pefile
from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_ESP, UC_X86_REG_ECX, UC_X86_REG_EAX, UC_X86_REG_EIP

SOURCE = ROOT / 'research/original/N2Game.exe'
BASELINE = ROOT / 'tests/fixtures/original-bonus.json'
OUTPUT = ROOT / 'tests/fixtures/original-bonus-audio.json'
PINS = {'source': 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0',
        'baseline': '466eebb13b7c5eed08b686de9e99be2e6858f537a780b913f5f99610ae58a123',
        'wave': '43dcbdcb99d80b5a75acdd9edbf3227831899de5a50b83249ba2ffb56ba5105e'}
assert hashlib.sha256(SOURCE.read_bytes()).hexdigest() == PINS['source']
assert hashlib.sha256(BASELINE.read_bytes()).hexdigest() == PINS['baseline']
PE = pefile.PE(str(SOURCE))
OBJECT, STOP = 0x20000000, 0x2000fff0


def put(vm, address, value):
    vm.mem_write(address, struct.pack('<I', value & 0xffffffff))


def get(vm, address, signed=False):
    return struct.unpack('<i' if signed else '<I', vm.mem_read(address, 4))[0]


def observe(case):
    vm = Uc(UC_ARCH_X86, UC_MODE_32)
    vm.mem_map(0x400000, (PE.OPTIONAL_HEADER.SizeOfImage + 4095) & ~4095)
    vm.mem_write(0x400000, PE.get_memory_mapped_image())
    vm.mem_map(0x10000000, 0x20000)
    vm.mem_map(OBJECT, 0x10000)
    vm.mem_map(0x30000000, 0x1000)
    clock, skip, draws = [0], [False], [0]
    units, calls = [], []
    put(vm, 0x4a3f84, 42)
    for module in PE.DIRECTORY_ENTRY_IMPORT:
        for imp in module.imports:
            if imp.name == b'GetTickCount':
                put(vm, imp.address, 0x30000000)
    put(vm, 0x4b6454, 0x20001000)
    put(vm, 0x20001008, 0x20002000)
    put(vm, 0x200020a8, 0x20003000)
    put(vm, 0x20003000, 0x20004000)
    put(vm, 0x20004014, 0x30000010)
    put(vm, OBJECT + 0x194, 0x20005000)
    put(vm, 0x4b640c, 0x20006000)
    put(vm, OBJECT + 0x1c, 10)
    # Execute the real rewind/Stop/Play wrappers. Only the three DirectSound
    # COM methods return inert success; no device or historical mixer is used.
    put(vm, 0x4a34b0, 1)
    put(vm, OBJECT + 0x5c8, 0x20009000)
    put(vm, OBJECT + 0x5cc, 0x20007000)
    put(vm, 0x20007000, 0x20008000)
    put(vm, 0x20008030, 0x30000030)
    put(vm, 0x20008034, 0x30000040)
    put(vm, 0x20008048, 0x30000050)

    def ret(args=0, value=0):
        sp = vm.reg_read(UC_X86_REG_ESP)
        vm.reg_write(UC_X86_REG_EAX, value & 0xffffffff)
        vm.reg_write(UC_X86_REG_ESP, sp + 4 + args)
        vm.reg_write(UC_X86_REG_EIP, get(vm, sp))

    def hook(vm, address, size, data):
        sp = vm.reg_read(UC_X86_REG_ESP)
        if address == 0x30000000:
            ret(value=clock[0])
        elif address == 0x30000010:
            ret(24)
        elif address in [0x4597a0, 0x4585c0]:
            ret()
        elif address == 0x459ba0:
            ret(4, int(skip[0]))
        elif address in [0x45a420, 0x45a370, 0x45a3e0]:
            assert vm.reg_read(UC_X86_REG_ECX) == OBJECT + 0x5c8
            calls.append({'kind': 'wrapper', 'address': f'{address:08X}',
                          'returnSite': f'{get(vm, sp):08X}',
                          'loop': get(vm, sp + 4) if address == 0x45a370 else None})
        elif address in [0x30000030, 0x30000040, 0x30000050]:
            n = {0x30000030: 4, 0x30000040: 2, 0x30000050: 1}[address]
            args = [get(vm, sp + 4 + index * 4) for index in range(n)]
            assert args[0] == 0x20007000
            calls.append({'kind': 'com', 'method': {0x30000030: 'Play', 0x30000040: 'SetCurrentPosition', 0x30000050: 'Stop'}[address],
                          'returnSite': f'{get(vm, sp):08X}', 'args': args[1:]})
            ret(n * 4)
        elif address == 0x45dec1:
            seed = (get(vm, 0x4a3f84) * 214013 + 2531011) & 0xffffffff
            units.append(((seed >> 16) & 0x7fff) % 10)
            draws[0] += 1

    vm.hook_add(UC_HOOK_CODE, hook)

    def call(entry, args=()):
        sp = 0x1001ff00
        put(vm, sp, STOP)
        for index, value in enumerate(args):
            put(vm, sp + 4 + index * 4, value)
        vm.reg_write(UC_X86_REG_ESP, sp)
        vm.reg_write(UC_X86_REG_ECX, OBJECT)
        vm.emu_start(entry, STOP, count=200000)
        assert vm.reg_read(UC_X86_REG_EIP) == STOP
        return vm.reg_read(UC_X86_REG_EAX) & 255

    call(0x453ab0, [case['before'], case['delta']])
    rows = []
    for index, expected in enumerate(case['frames']):
        clock[0] = expected['time']
        skip[0] = case['skipAt'] is not None and clock[0] >= case['skipAt']
        units.clear()
        calls.clear()
        active = bool(call(0x453b00))
        actual = {'time': clock[0], 'active': active,
                  'fields': [get(vm, OBJECT + i * 4, signed=True) for i in range(9)],
                  'units': list(units), 'rngState': get(vm, 0x4a3f84), 'rngDraws': draws[0]}
        if 'fields' in expected:
            assert actual == expected, (index, actual, expected)
        rows.append({'index': index, **actual, 'calls': list(calls)})
    return {key: case[key] for key in ['before', 'delta', 'skipAt']} | {'frames': rows}


def export():
    baseline = json.loads(BASELINE.read_text(encoding='utf8'))
    manifest = json.loads((ROOT / 'framework/data/manifest.json').read_bytes())
    resource = manifest['resources']['install/public/bonus/bonus.wav']
    assert resource['sha256'] == PINS['wave']
    wave = next(row for row in manifest['objects'] if row['sha256'] == PINS['wave'])
    assert hashlib.sha256((source_path(wave['path'])).read_bytes()).hexdigest() == PINS['wave']
    result = {'formatVersion': 1, 'sourceSha256': PINS['source'],
              'baselineSha256': PINS['baseline'], 'cases': [],
              'resource': {'path': 'install/public/bonus/bonus.wav', 'sha256': PINS['wave'],
                           'binding': 'Static original 00453910 sound load into this+0x5C8; this initializer is not run by the isolated loop.'},
              'method': {'executed': ['00453AB0 init counters', '00453B00 update/render', '00453E30 numeric helper and CRT RNG',
                                      '0045A420 rewind', '0045A370 play wrapper', '0045A3E0 stop wrapper'],
                         'isolated': ['GetTickCount', 'input device', 'drawing COM and FLC callback', 'DirectSound SetCurrentPosition/Stop/Play return success'],
                         'audioEnabled': True, 'historicalMixerOrWaveformMeasured': False}}
    for index, case in enumerate(baseline['cases']):
        observed = observe(case)
        observed['baselineCaseIndex'] = index
        result['cases'].append(observed)
    # The legacy 16-ms stream does not hit the strict 10-ms boundary. These are
    # separately labelled controlled clock/input cases, not legacy frames.
    times = [0, 0, 1400, 1401, 1411, 1412, 1422, 1423, 1600, 1601, 1611, 1612, 1613, 1620, 3120, 3121, 3122]
    result['controlledCases'] = []
    for delta in [500, -500]:
        case = {'before': 1000, 'delta': delta, 'skipAt': 1620,
                'frames': [{'time': time} for time in times]}
        observed = observe(case)
        observed['id'] = 'strict-boundary-and-skip-' + ('positive' if delta > 0 else 'negative')
        result['controlledCases'].append(observed)
    matched = sum(len(c['frames']) for c in result['cases'])
    assert matched == 1529
    for case in result['cases'] + result['controlledCases']:
        for frame in case['frames']:
            calls = frame['calls']
            if not calls:
                continue
            assert [c['method'] for c in calls if c['kind'] == 'com'] == ['SetCurrentPosition', 'Stop', 'Play']
            assert [c['args'] for c in calls if c['kind'] == 'com'] == [[0], [], [0, 0, 0]]
            assert [c['returnSite'] for c in calls if c['kind'] == 'wrapper'] == ['00453CAB', '00453CB3', '0045A39C']
            assert frame['fields'][6] == 2
    assert [sum(bool(f['calls']) for f in c['frames']) for c in result['cases']] == [0, 1, 50, 3, 50, 35, 35]
    for case in result['controlledCases']:
        assert not case['frames'][3]['calls']  # Enter counting before first increment.
        assert not case['frames'][4]['calls']  # Exactly 10 ms is insufficient.
        assert case['frames'][5]['calls']      # 11 ms produces the first pulse.
        assert not case['frames'][6]['calls']  # Again exactly 10 ms.
        assert case['frames'][7]['calls']
        assert not next(f for f in case['frames'] if f['time'] == 1620)['calls']
        assert case['frames'][-1]['active'] is False
    result['matchedBaselineFrames'] = matched
    result['controlledFrames'] = sum(len(c['frames']) for c in result['controlledCases'])
    result['baselineSoundSubmissions'] = 174
    return result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    result = export()
    data = (json.dumps(result, ensure_ascii=False, indent=2) + '\n').encode('utf8')
    if args.check:
        assert OUTPUT.read_bytes() == data, 'Original bonus audio fixture differs from a fresh execution'
    else:
        OUTPUT.write_bytes(data)
    print(json.dumps({'verified': True, 'check': args.check,
                      'sha256': hashlib.sha256(data).hexdigest(),
                      'matchedBaselineFrames': result['matchedBaselineFrames'],
                      'controlledFrames': result['controlledFrames'],
                      'baselineSoundSubmissions': result['baselineSoundSubmissions']}))


if __name__ == '__main__':
    main()
