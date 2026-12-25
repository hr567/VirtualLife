"""Recompute four original spirit-appearance and level-panel audio vectors.

Default generation refuses to overwrite an existing fixture. --check executes
exactly four target vectors and compares the complete fixture without changing
it. Each invocation keeps its source/provenance/partial-event logs under
output/native-spirit-level-audio/<unique-run>/, including failures.
Use --run-dir to select a new, exclusive log directory instead.

Actual native sound wrappers and buffered-key queries execute. Resource/device
factory, COM, graphics, input acquisition and clocks are controlled; this does
not run the original GUI or play physical audio. No prior output is required.
"""
import argparse
from datetime import datetime, timezone
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import traceback
import uuid

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / 'tools/resources'))
from source_paths import source_path
OUTPUT = ROOT / 'tests/fixtures/original-spirit-level-audio.json'
LOGS = ROOT / 'output/native-spirit-level-audio'
MAX_STAGE_BYTES = 8 * 1024 * 1024

CASES = [
    {'name': 'spirit1-immediate-enter', 'kind': 'spirit', 'stage': 5, 'sex': 0,
     'spirit': 1, 'input': 'enter'},
    {'name': 'spirit0-die-help', 'kind': 'spirit', 'stage': 5, 'sex': 0,
     'spirit': 0, 'input': 'enter'},
    {'name': 'level0-strict-timeout', 'kind': 'level', 'mode': 0,
     'input': 'none', 'elapsed': [4999, 5000, 5001]},
    {'name': 'level1-early-enter', 'kind': 'level', 'mode': 1,
     'input': 'enter', 'elapsed': [1]},
]

PINS = {
    'assets/catalog/maps.json': '943f74824357b164ea9d94404db61ea206016a82274614a4885bcd0481bb5154',
    'assets/catalog/native-map-events.json': '3994067d17cb7a9a041854a8cde7937101f9374ffa935638f830de30fd974071',
    'assets/game/objects/06/06d4496396e840748e791afa69c16e57936b8af473afbabe61ca72b94ad81c88.wav': '06d4496396e840748e791afa69c16e57936b8af473afbabe61ca72b94ad81c88',
    'assets/game/objects/08/08dde2a0944ecf508473df30995bf737f902c8e20cd703937ea6ebc77f9c58fa.flc': '08dde2a0944ecf508473df30995bf737f902c8e20cd703937ea6ebc77f9c58fa',
    'assets/game/objects/2e/2e3e89a5b560061a34c9eacf6013e3035470ad8a676e1fd05fb31fec2c52640e.wav': '2e3e89a5b560061a34c9eacf6013e3035470ad8a676e1fd05fb31fec2c52640e',
    'assets/game/objects/47/475b292638df2a8d5684e0e4b411ef06140a32984ac1f844580d4e86986de20d.flc': '475b292638df2a8d5684e0e4b411ef06140a32984ac1f844580d4e86986de20d',
    'assets/game/objects/49/49ef9062ebc33ca47ee4446e556fac3b556a4aac0191888464aef37fb128c16f.flc': '49ef9062ebc33ca47ee4446e556fac3b556a4aac0191888464aef37fb128c16f',
    'assets/game/objects/4e/4ebf402cc538c50005427a22229c411250fdd432f3d67c12998a3dd756a62bb8.bmp': '4ebf402cc538c50005427a22229c411250fdd432f3d67c12998a3dd756a62bb8',
    'assets/game/objects/4e/4ed9f3469f4abaa16206f80cc72da7cb84aa613ecda11cc15f9b4fde1d0c678c.flc': '4ed9f3469f4abaa16206f80cc72da7cb84aa613ecda11cc15f9b4fde1d0c678c',
    'assets/game/objects/64/6433302e975727c0ea638b435d68f03a062bfe496026cca778b65b45fc3b165d.flc': '6433302e975727c0ea638b435d68f03a062bfe496026cca778b65b45fc3b165d',
    'assets/game/objects/85/85e3b92d7158adf0aaa67446e7961ccb9605bc6ea2f64e1a0eee37f0633dbf0e.wav': '85e3b92d7158adf0aaa67446e7961ccb9605bc6ea2f64e1a0eee37f0633dbf0e',
    'assets/game/objects/92/924e96dfea9098fa01efe3b90fbc3ecf3b7f567098bf630c9167e7c6b9fa2de9.bmp': '924e96dfea9098fa01efe3b90fbc3ecf3b7f567098bf630c9167e7c6b9fa2de9',
    'assets/game/objects/99/99b26d611eba452ffedc65cbe3b62e3d806fa64a86662e9e0f00243b527817b9.wav': '99b26d611eba452ffedc65cbe3b62e3d806fa64a86662e9e0f00243b527817b9',
    'assets/game/objects/9a/9a243f5fecd288f1538ee10e0ce0910bfe742d80235ddcacd5d7133e990d237f.flc': '9a243f5fecd288f1538ee10e0ce0910bfe742d80235ddcacd5d7133e990d237f',
    'assets/game/objects/bb/bbc9e1b6cb5a0cff216dfc6813dd1df36279a0024e21d6c866f0437532537b20.bmp': 'bbc9e1b6cb5a0cff216dfc6813dd1df36279a0024e21d6c866f0437532537b20',
    'assets/game/objects/bd/bd12641823cb97bc3f15098dcee9c17608ac92a067f362fe9e731e2cd9f6c3b6.bmp': 'bd12641823cb97bc3f15098dcee9c17608ac92a067f362fe9e731e2cd9f6c3b6',
    'assets/game/objects/c8/c8093ae4e35ccc911b4c88b30584eef8aaf8d9310e9eb451d4410663de9d0642.wav': 'c8093ae4e35ccc911b4c88b30584eef8aaf8d9310e9eb451d4410663de9d0642',
    'assets/game/objects/ed/ed05b2f6ea2fc1062f8f4159bc5ec165ff20f47ec9008513f48bb97bb935bf65.flc': 'ed05b2f6ea2fc1062f8f4159bc5ec165ff20f47ec9008513f48bb97bb935bf65',
    'assets/game/objects/fe/fef07d609ecfe28039a3247c32e389ef0f79dd02812f630d563dc2bad90cedc0.flc': 'fef07d609ecfe28039a3247c32e389ef0f79dd02812f630d563dc2bad90cedc0',
    'assets/manifest.json': '48b612582a918cb4e9962fed9a419e0c80d0ecec115ae344588a06d381da34a5',
    'research/original/N2Game.exe': 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0',
    'research/tools/python-packages/ordlookup/__init__.py': 'fe7e3869702abb571846d74bc34ea4966e8f75a6603530fe3f9e03c982d736a7',
    'research/tools/python-packages/ordlookup/oleaut32.py': 'd3199a7ea2f1ef42a93cb8b20acc752de67789671cb4248584e2b43f441e5aaf',
    'research/tools/python-packages/ordlookup/ws2_32.py': '0879ce2fee63d738838f61332e69a149d463c177649c78935295d7f335604810',
    'research/tools/python-packages/ordlookup/wsock32.py': 'f029bc58669eae582a7087c630fd8be8f9f5aa2df6f7cecaa13f8f1e1199ed17',
    'research/tools/python-packages/pefile.py': '0d0eb68f0f169182613dc64b3ab50b20855508c1c1d2faafe8fccf23edb6a345',
    'research/tools/python-packages/unicorn/__init__.py': '0e8ac7115c755994a968fa865bd1b2f2075edea715c17e91d62af2cc52c13392',
    'research/tools/python-packages/unicorn/arm64_const.py': 'ddadd814eccd0a312bb43da7b4f2298690660bd5698c27edc306b1d981cff972',
    'research/tools/python-packages/unicorn/arm_const.py': 'ace0c3e49f61649034a1bec4279576b67e064df146ea8062c67e68dc14e6eb7b',
    'research/tools/python-packages/unicorn/include/unicorn/arm.h': '7746a8a6714ddfce7036a3d41c4d26c59b3edaf532458f8a8a35127eb61b0381',
    'research/tools/python-packages/unicorn/include/unicorn/arm64.h': 'a0f19ff95563eb45ec1b78dfd759e1b23ac19ee562ee8554a5270bb53144621c',
    'research/tools/python-packages/unicorn/include/unicorn/m68k.h': '1647203eb80ee34891ff7ec217e3d2b6b1b14532df32d33e75a5738b546050b1',
    'research/tools/python-packages/unicorn/include/unicorn/mips.h': 'e3aa91f7c2aeda746abfe1fb44e4de3cbe866517a478f1acc7739b7e6474754d',
    'research/tools/python-packages/unicorn/include/unicorn/platform.h': 'a1b9ae7e9384ad18942b7abaaaf62d51d604e3722753d7e20dd1b82b1eb00b9f',
    'research/tools/python-packages/unicorn/include/unicorn/ppc.h': '402f7db37c4a4f8b90c5e2f80b85dee031d814b37aed7c5a671a601f4a42a80c',
    'research/tools/python-packages/unicorn/include/unicorn/riscv.h': '313cf8db927aa8501496ff5c89fffc2a690837fe394a25d7dcbd7d4caafa7e64',
    'research/tools/python-packages/unicorn/include/unicorn/s390x.h': '591db40b7c93b1584da3b93a98ccc01ef2df89c9be3c3d348721b8cccff187c8',
    'research/tools/python-packages/unicorn/include/unicorn/sparc.h': '4f4ffd28c02be0fe1f18695f755b8a5964d07d563c5f32156c716acf69e96bc5',
    'research/tools/python-packages/unicorn/include/unicorn/tricore.h': '4a6baa756c91c2ef74813d95800d556e89b133a860ea6970160332f32aaa3fab',
    'research/tools/python-packages/unicorn/include/unicorn/unicorn.h': '0414b3948a8bdd3f28451f7f2ae03b5c790d08ea93e6e02b2e4db19a0de49507',
    'research/tools/python-packages/unicorn/include/unicorn/x86.h': 'dd75a7680a5552717a4abe559c10f5b805f7c68ae6f2be9729387f2300860c0f',
    'research/tools/python-packages/unicorn/lib/unicorn.dll': '010d85dce84b8f6ffaec3d5420f1b5f7768f859eb831be574c7da23e656ee8f1',
    'research/tools/python-packages/unicorn/lib/unicorn.lib': '60a95ffb6572942b7db1f57901d23e664ed22a54a7d92dfcad15fc3e3ef1f724',
    'research/tools/python-packages/unicorn/m68k_const.py': 'af95f32f2810fe19888ac723db70c74c7fb1df2bc8ba3578ede0a28b8eca94a7',
    'research/tools/python-packages/unicorn/mips_const.py': '087925a25a128662e095bb861af3c38a2a6c522fc21e222e31b71aeacaaa63d3',
    'research/tools/python-packages/unicorn/ppc_const.py': '11e0c52a1c137874352119fb3d1621639079feda6574ee575271ef683a0a8f17',
    'research/tools/python-packages/unicorn/py.typed': 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855',
    'research/tools/python-packages/unicorn/riscv_const.py': '86e08d5f6327d154306d5d02899331892de6f44020ff86900a84d2b212205925',
    'research/tools/python-packages/unicorn/s390x_const.py': '4f6194d1697d8684921782a81f494458dc859f8ebf2f78e30f673bd5f7cd590f',
    'research/tools/python-packages/unicorn/sparc_const.py': '9dd58fa5aeab225a0f8186f653f5c8fc5fd161b75ccc6a541e5af79f36af2698',
    'research/tools/python-packages/unicorn/tricore_const.py': '88310f61e12b731b2550031eb6423fbf815e66428b483132d3df47614c9d53ae',
    'research/tools/python-packages/unicorn/unicorn.py': '2aed71e6d5bc60807198cdcc3ed43a485a7acae1f41f08d986137afc55df2029',
    'research/tools/python-packages/unicorn/unicorn_const.py': 'c21d7c49f62296591a5f09ed0119ef95083b82f5f3f66b829578784c7b164368',
    'research/tools/python-packages/unicorn/unicorn_py2.py': 'b82ccc7c00762e10f0326e8d8ad4381872cf531799d5e003ad52c9d7ac61ae42',
    'research/tools/python-packages/unicorn/unicorn_py3/__init__.py': '2cd4a0d95ef236b5b9e3efb68b20fb6a6d1fb4190db2e9cc0a6447eb2c0aa755',
    'research/tools/python-packages/unicorn/unicorn_py3/arch/__init__.py': 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855',
    'research/tools/python-packages/unicorn/unicorn_py3/arch/arm.py': 'd486ff4a9c3f797e5e57a5201a1e2304b97a54b6bc61e320062f1290f4e3dc33',
    'research/tools/python-packages/unicorn/unicorn_py3/arch/arm64.py': '2e393f3f863da1576619e03abcbda2a2e2e54d673aac98979cf0b6caed8926b4',
    'research/tools/python-packages/unicorn/unicorn_py3/arch/intel.py': 'b3b8338a85ac74623e7a67dfb4f44dc9933786a329e64d772987490dbf751637',
    'research/tools/python-packages/unicorn/unicorn_py3/arch/types.py': '525ed179db874a13291f9469bd6243e7293aba17454de9b10a9227106d093787',
    'research/tools/python-packages/unicorn/unicorn_py3/unicorn.py': 'b4de7d560790a587157b17edd71c83b4f2d2bade2447d1a5433c497468ac8aeb',
    'research/tools/python-packages/unicorn/x86_const.py': 'd7663db6425f52838f3e79e45a8fe22b6c02be7edb44367ea2118aec04ee5728',
    'tests/tools/original/export-native-map-events.py': '9c68def2c61f8c0808b9a87f44827b7b054d0795f839f3b32b6eb081709adae5',
    'tests/tools/original/original-save-vectors.py': 'ad52aa177ba39cd1d10c56f1128cdeee056079d92e708a2c4ef2b3fdd0f9e107',
}

# These two historical metadata values are retained solely to reproduce the
# already validated fixture byte for byte. The old method mentions --stage;
# this portable entry instead uses the CLI documented above. The historical
# prepared digest is NOT a claim about this invocation's current source pins.
# Current pins, interpreter and runner are recorded separately in provenance.
BASELINE_METHOD = 'AUDIT32 bounded native observer preparation. No emulation without --stage.\n\nFour full target-routine vectors; real sound Constructor/Load/Play/Stop/Release\nand buffered-key query instructions. Graphics, audio-file/device factory, COM,\ninput acquisition and clocks are explicitly controlled. No product writes.\n'
BASELINE_PREPARED_PINS_SHA256 = '0b67789c54a8b3587c74b6cc2b13829634902a63a19759b0aae310ac49868d9a'
BASELINE_FIXTURE_SHA256 = '7f63191b6d03b68b0c8d121807a6c07fc0a3c701b1dabdcf7a07a1f24bf8d1f8'
BASELINE_LIMITS = ['Controlled native execution, not original GUI or physical audio.', 'Resource factory returns inert COM buffers; PCM loading/playback is not executed.', 'Input acquisition is injected; native buffered-key queries and exit branches execute.', 'Spirit acquisition clock advances 16 ms to preserve the existing catalog projection.', 'Center-opening graphics routine remains the existing recorder call stub.']

def sha(data):
    return hashlib.sha256(data).hexdigest()


def encode(value):
    return (json.dumps(value, ensure_ascii=False, sort_keys=True, indent=2) + '\n').encode('utf8')


def write_new(path, value):
    data = encode(value)
    assert len(data) < 4 * 1024 * 1024, 'Artifact byte limit'
    used = sum(item.stat().st_size for item in path.parent.iterdir() if item.is_file())
    assert used + len(data) < MAX_STAGE_BYTES, 'Run byte limit before artifact write'
    with path.open('xb') as stream:
        stream.write(data)


def pin_sources():
    rows = []
    for name, expected in PINS.items():
        path = source_path(name)
        data = path.read_bytes()
        assert sha(data) == expected, f'Changed source or resource: {name}'
        rows.append({'path': name, 'bytes': len(data), 'sha256': expected})
    return rows


def load_observer():
    spec = importlib.util.spec_from_file_location('audit32_graphics', ROOT / 'tests/tools/original/export-native-map-events.py')
    old = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(old)
    return old


def definitions(old):
    o = old.o
    from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_ECX, UC_X86_REG_EIP, UC_X86_REG_ESP

    class Probe(old.Presentation):
        def __init__(self, case, journal):
            self.case = case
            self.journal = journal
            self.recording = False
            self.instructions = 0
            self.deadline = time.monotonic() + 15
            self.calls = []
            self.journal_bytes = 0
            self.bindings = {}
            self.stack = []
            self.key_stack = []
            self.constructors = []
            self.acquisitions = 0
            self.clock_reads = 0
            self.wait_baseline = None
            self.last_elapsed = None
            super().__init__()
            self.vtable = 0x200F2000
            for slot in range(25):
                o.put(self.vm, self.vtable + slot * 4, 0x30000500 + slot * 16)
            self.device = 0x200F9000
            self.device_handle = 0x200F9100
            o.put(self.vm, self.device, self.device_handle)
            o.put(self.vm, 0x4B61B0, self.device)
            o.put(self.vm, 0x4A34B0, 1)
            self.input_object = 0x200F8000
            o.put(self.vm, 0x4B640C, self.input_object)
            self.recording = True

        def return_address(self):
            return o.get(self.vm, self.vm.reg_read(UC_X86_REG_ESP), signed=False)

        def words(self, obj):
            return [o.get(self.vm, obj + offset, signed=False) for offset in [0, 4, 8]]

        def event(self, kind, **fields):
            assert len(self.calls) < 2000, 'Event count limit'
            row = {'index': len(self.calls), 'kind': kind, 'at': self.clock,
                   'submittedFrames': len(self.frames), **fields}
            data = (json.dumps(row, ensure_ascii=False, sort_keys=True) + '\n').encode('utf8')
            self.journal_bytes += len(data)
            assert self.journal_bytes < 1024 * 1024, 'Per-vector journal byte limit'
            used = sum(item.stat().st_size for item in Path(self.journal.name).parent.iterdir() if item.is_file())
            assert used + len(data) < MAX_STAGE_BYTES - 65536, 'Stage byte limit before event write'
            self.journal.write(data)
            self.journal.flush()
            self.calls.append(row)

        def hook(self, vm, address, size, data):
            self.last_address = address
            self.instructions += 1
            assert self.instructions <= 2_000_000, 'Per-vector instruction limit'
            if self.instructions % 1024 == 0:
                assert time.monotonic() < self.deadline, 'Per-vector time limit'
            if not self.recording:
                return super().hook(vm, address, size, data)
            obj = vm.reg_read(UC_X86_REG_ECX)
            assert len(self.frames) <= 100, 'Frame limit'
            entries = {0x45A300: 'Constructor', 0x45A330: 'Load',
                       0x45A370: 'Play', 0x45A3E0: 'Stop', 0x45A310: 'Release'}
            exits = {0x45A30C: 'Constructor', 0x45A366: 'Load',
                     0x45A3DD: 'Play', 0x45A412: 'Stop', 0x45A32E: 'Release'}
            if address in entries:
                method = entries[address]
                fields = {'method': method, 'address': address, 'object': obj,
                          'callerReturn': self.return_address(), 'objectWords': self.words(obj),
                          'parentWrapper': self.stack[-1]['method'] if self.stack else None}
                if method == 'Constructor':
                    assert obj not in self.constructors
                    self.constructors.append(obj)
                else:
                    assert obj in self.constructors
                if method == 'Load':
                    name = old.resource(o.cstring(vm, self.arg(1)).decode('ascii'))
                    assert self.arg(0) == self.device
                    self.audio[obj] = name
                    fields.update(resource=name, device=self.arg(0))
                elif method == 'Play':
                    assert self.arg(0) == 0, 'Unplanned looping sound'
                    fields['argument'] = self.arg(0)
                    self.sounds.append({'at': self.clock, 'resource': self.audio[obj],
                                        'durationMs': old.duration_ms(self.audio[obj])})
                if method not in ['Constructor', 'Load']:
                    fields.update(buffer=self.bindings[obj], resource=self.audio[obj])
                self.stack.append({'method': method, 'object': obj})
                self.event('wrapperEntry', **fields)
                return  # All sound wrapper instructions execute.
            if address in exits:
                entry = self.stack.pop()
                assert entry['method'] == exits[address]
                words = self.words(entry['object'])
                method = entry['method']
                if method == 'Constructor':
                    assert words == [0, 0, 0]
                elif method == 'Load':
                    assert words == [self.device, self.bindings[entry['object']], 0]
                elif method == 'Release':
                    assert words == [0, 0, 0]
                else:
                    assert words[2] == (1 if method == 'Play' else 0)
                self.event('wrapperReturn', address=address, **entry, objectWords=words,
                           eax=vm.reg_read(UC_X86_REG_EAX))
                return
            if address == 0x45D450:
                assert self.stack[-1]['method'] == 'Load'
                owner = self.stack[-1]['object']
                name = old.resource(o.cstring(vm, self.arg(1)).decode('ascii'))
                assert self.arg(0) == self.device_handle and name == self.audio[owner]
                assert owner not in self.bindings
                buffer = 0x200F3000 + len(self.bindings) * 0x100
                self.bindings[owner] = buffer
                o.put(vm, buffer, self.vtable)
                self.event('controlledFactory', address=address, object=owner, resource=name,
                           deviceHandle=self.arg(0), buffer=buffer, controlledReturn=buffer)
                self.ret(value=buffer)  # cdecl: native Load removes the arguments.
                return
            if 0x30000500 <= address < 0x30000690 and (address - 0x30000500) % 16 == 0:
                slot = (address - 0x30000500) // 16
                assert slot in [2, 12, 18], ('Unexpected COM method', slot)
                method = {2: 'Release', 12: 'Play', 18: 'Stop'}[slot]
                owner = self.stack[-1]['object']
                assert self.stack[-1]['method'] == method
                assert self.arg(0) == self.bindings[owner]
                arguments = [self.arg(i) for i in range(1, 4)] if slot == 12 else []
                assert not arguments or arguments == [0, 0, 0]
                self.event('COM', method=method, slot=slot, object=owner, buffer=self.arg(0),
                           resource=self.audio[owner], arguments=arguments, controlledReturn=0)
                self.ret(16 if slot == 12 else 4, value=0)
                return
            if address in [0x45A420, 0x45A440]:
                raise AssertionError('Unexpected audio reset/status polling')

            if address == 0x4597A0:
                self.acquisitions += 1
                assert self.acquisitions <= 3
                pressed = self.case['input'] == 'enter'
                o.put(vm, obj + 0x330, 1)
                o.put(vm, obj + 0x124, int(pressed))
                o.put(vm, obj + 0x228, 0x1C if pressed else 0)
                o.put(vm, obj + 0x22C, 0x80 if pressed else 0)
                # Old Presentation's acquisition executes one GetTickCount call
                # at 004597A9 and advances its controlled clock by 16 ms. Retain
                # that exact spirit projection; level clocks are explicit below.
                advance = 16 if self.case['kind'] == 'spirit' else 0
                self.clock += advance
                self.event('controlledInputAcquisition', address=address, object=obj,
                           acquisition=self.acquisitions, scanCode=0x1C if pressed else None,
                           pressed=pressed, count=int(pressed), controlledClockAdvance=advance)
                self.ret()
                return
            if address == 0x459B60:
                self.key_stack.append(self.arg(0))
                self.event('keyQueryEntry', address=address, scanCode=self.arg(0),
                           callerReturn=self.return_address())
                return
            if address in [0x459B92, 0x459B97]:
                key = self.key_stack.pop()
                self.event('keyQueryReturn', address=address, scanCode=key,
                           result=vm.reg_read(UC_X86_REG_EAX) & 0xFF)
                return
            if address == 0x459A20:
                self.event('controlledMouseQuery', address=address,
                           rectangle=[self.arg(i) for i in range(4)], controlledReturn=0)
                self.ret(16, value=0)
                return
            if address == 0x30000100:
                delay = self.arg(0)
                self.event('controlledSleep', requestedMs=delay)
                self.clock += delay
                self.ret(4)
                return
            if address == 0x30000110:
                assert self.case['kind'] == 'level', 'Unplanned spirit clock query'
                if self.clock_reads == 0:
                    assert self.clock == 1140
                    self.wait_baseline = self.clock
                else:
                    assert self.clock_reads <= len(self.case['elapsed'])
                    self.clock = self.wait_baseline + self.case['elapsed'][self.clock_reads - 1]
                self.clock_reads += 1
                self.event('controlledClockReturn', value=self.clock,
                           elapsedMs=self.clock - self.wait_baseline,
                           callerReturn=self.return_address())
                self.ret(value=self.clock)
                return
            if address in [0x424DB2, 0x424E18]:
                self.last_elapsed = vm.reg_read(UC_X86_REG_EAX)
                self.event('timeoutCompare', address=address, nativeElapsedMs=self.last_elapsed,
                           threshold=5000)
            elif address == 0x424E1F:
                self.event('levelExit', address=address, nativeElapsedMs=self.last_elapsed)
            elif address == 0x41F33B:
                self.event('spiritDescriptionExit', address=address)
            elif address == 0x41F361:
                self.event('dieHelpEntry', address=address)
            elif address == 0x41F4A2:
                self.event('dieHelpFramesComplete', address=address)
            elif address in [0x424E78, 0x41F567]:
                self.event('routineReturn', address=address)
            elif address == 0x456C20:
                self.event('submitFrame', address=address, layers=self.layers.copy())
            return super().hook(vm, address, size, data)

    return Probe


def validate(probe, expected):
    case = probe.case
    if case['kind'] == 'spirit':
        projection = {key: case[key] for key in ['stage', 'sex', 'spirit']}
        projection.update(traveling=False, travelIndex=None, resources=probe.resources,
                          frames=probe.frames, sounds=probe.sounds)
    else:
        projection = {'resources': probe.resources, 'frames': probe.frames, 'sounds': probe.sounds,
                      'numbers': probe.numbers, 'opening': probe.opening}
    assert projection == expected, 'Old catalog projection differs'
    assert not probe.stack and not probe.key_stack
    entries = [row for row in probe.calls if row['kind'] == 'wrapperEntry']
    com = [row for row in probe.calls if row['kind'] == 'COM']
    objects = probe.constructors
    assert len(objects) == (2 if case['kind'] == 'spirit' else 1)
    a = objects[0]
    expected_com = [(a, 'Stop'), (a, 'Play')]
    if len(objects) == 2:
        b = objects[1]
        expected_com += [(b, 'Stop'), (b, 'Play'), (a, 'Stop'), (b, 'Stop'),
                         (b, 'Release'), (a, 'Release')]
    else:
        expected_com += [(a, 'Stop'), (a, 'Release')]
    assert [(row['object'], row['method']) for row in com] == expected_com
    terminal_stops = [row for row in entries if row['method'] == 'Stop' and row['parentWrapper'] is None]
    assert len(terminal_stops) == len(objects)
    assert all(row['submittedFrames'] == len(probe.frames) for row in terminal_stops)
    queries = [row for row in probe.calls if row['kind'] == 'keyQueryReturn']
    if case['kind'] == 'spirit':
        assert [(row['scanCode'], row['result']) for row in queries] == [(0x1C, 1)]
        assert probe.acquisitions == 1 and probe.clock_reads == 0
        die = [row for row in probe.calls if row['kind'] == 'dieHelpEntry']
        assert len(die) == int(case['spirit'] == 0)
        assert len(probe.frames) == (32 if case['spirit'] == 0 else 22)
        assert probe.clock == (1576 if case['spirit'] == 0 else 1376)
        if die:
            done = next(row for row in probe.calls if row['kind'] == 'dieHelpFramesComplete')
            assert terminal_stops[0]['index'] > done['index']
    else:
        comparisons = [row['nativeElapsedMs'] for row in probe.calls if row['kind'] == 'timeoutCompare']
        assert comparisons == case['elapsed']
        assert probe.clock_reads == len(case['elapsed']) + 1
        assert probe.acquisitions == len(case['elapsed'])
        assert [row['requestedMs'] for row in probe.calls if row['kind'] == 'controlledSleep'] == [10] * 14 + [1000]
        expected_keys = [(0x1C, 1)] if case['input'] == 'enter' else [(0x1C, 0), (0x39, 0), (1, 0)] * 2
        assert [(row['scanCode'], row['result']) for row in queries] == expected_keys
        assert len(probe.frames) == 14
        assert terminal_stops[0]['at'] == 1140 + case['elapsed'][-1]
    assert probe.calls[-1]['kind'] == 'routineReturn'
    return {'case': case, 'oldCatalogProjectionExact': True, 'projection': projection,
            'calls': probe.calls, 'nativeInstructionsIncludingMachineInitialization': probe.instructions,
            'finalClock': probe.clock}


def worker(run_name, token, run_directory):
    assert len(run_name) == 32 and all(character in '0123456789abcdef' for character in run_name)
    directory = Path(run_directory).resolve()
    started = json.loads((directory / 'started.json').read_text(encoding='utf8'))
    assert started['token'] == token and started['runName'] == run_name
    assert not (directory / 'result.json').exists()
    rows = []
    current = None
    probe = None
    try:
        sources = pin_sources()
        old = load_observer()
        Probe = definitions(old)
        catalog = json.loads((ROOT / 'framework/data/catalog/native-map-events.json').read_text(encoding='utf8'))
        for case in CASES:
            current = case['name']
            probe = None
            with (directory / f'{current}.events.jsonl').open('xb') as journal:
                probe = Probe(case, journal)
                if case['kind'] == 'spirit':
                    for address, value, width in [(0x4B649E, case['stage'], 2), (0x4B6498, case['sex'], 2),
                                                   (0x4B64AC, 0, 4), (0x4B51AC, 0, 4)]:
                        old.o.put(probe.vm, address, value, width)
                    pointer = 0x200E0000
                    old.o.put(probe.vm, pointer + 8, case['spirit'], 2)
                    probe.call(0x41EA10, this=pointer)
                    expected = next(row for row in catalog['attach'] if row['stage'] == case['stage']
                                    and row['sex'] == case['sex'] and row['spirit'] == case['spirit']
                                    and not row['traveling'])
                else:
                    probe.call(0x424AE0, [case['mode']])
                    expected = catalog['levels'][case['mode']]
                row = validate(probe, expected)
                write_new(directory / f'{current}.json', row)
                rows.append(row)
            assert sum(path.stat().st_size for path in directory.iterdir() if path.is_file()) < MAX_STAGE_BYTES
        assert pin_sources() == sources
        fixture = {'schema': 1, 'method': BASELINE_METHOD, 'cases': rows,
                   'preparedPinsSha256': BASELINE_PREPARED_PINS_SHA256,
                   'limits': BASELINE_LIMITS}
        encoded = encode(fixture)
        assert sha(encoded) == BASELINE_FIXTURE_SHA256, 'Recomputed fixture differs from the approved baseline'
        write_new(directory / 'fixture.json', fixture)
        write_new(directory / 'result.json', {'status': 'recomputed', 'targetRoutineRuns': 4,
                                              'fixtureSha256': sha(encoded)})
    except BaseException as exc:
        failure = {'status': 'failed', 'currentVector': current, 'completedVectors': len(rows),
                   'error': str(exc), 'traceback': traceback.format_exc()}
        if probe is not None:
            failure.update(lastAddress=probe.last_address, instructionCount=probe.instructions,
                           eip=probe.vm.reg_read(old.o.UC_X86_REG_EIP))
        write_new(directory / 'failure.json', failure)
        raise


def launch(check, run_directory=None):
    if check:
        expected = OUTPUT.read_bytes()
        assert sha(expected) == BASELINE_FIXTURE_SHA256, 'Existing fixture differs from the approved baseline'
    else:
        if OUTPUT.exists():
            raise FileExistsError(f'Refusing to overwrite {OUTPUT}; use --check to verify it')
        expected = None
    run_name = uuid.uuid4().hex
    directory = Path(run_directory).resolve() if run_directory else LOGS / run_name
    directory.mkdir(parents=True)
    token = str(uuid.uuid4())
    source = Path(__file__).read_bytes()
    with (directory / 'snapshot-runner.py').open('xb') as stream:
        stream.write(source)
    write_new(directory / 'started.json', {'runName': run_name, 'token': token, 'parentPid': os.getpid(),
                                          'startedAtUtc': datetime.now(timezone.utc).isoformat(),
                                          'mode': 'check' if check else 'generate',
                                          'maxTargetRuns': 4, 'timeoutSeconds': 60})
    print(f'Native evidence logs: {directory}', flush=True)
    try:
        sources = pin_sources()
        interpreter = Path(sys.executable).resolve()
        write_new(directory / 'provenance.json', {
            'runner': {'path': Path(__file__).resolve().relative_to(ROOT).as_posix(), 'sha256': sha(source)},
            'interpreter': {'path': str(interpreter), 'sha256': sha(interpreter.read_bytes())},
            'sources': sources, 'cases': CASES,
            'fixtureMetadata': 'Historical baseline metadata is preserved; current sources are recorded here.',
            'baselineFixtureSha256': BASELINE_FIXTURE_SHA256,
        })
        with (directory / 'worker.stdout.txt').open('xb') as stdout, (directory / 'worker.stderr.txt').open('xb') as stderr:
            result = subprocess.run([sys.executable, '-B', str(Path(__file__).resolve()),
                                     '--worker', run_name, '--token', token,
                                     '--run-dir', str(directory)], cwd=str(ROOT),
                                    stdin=subprocess.DEVNULL, stdout=stdout, stderr=stderr,
                                    timeout=60, creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        assert result.returncode == 0, f'Worker failed: {result.returncode}; see retained logs'
        assert pin_sources() == sources
        assert Path(__file__).read_bytes() == source, 'Runner changed during execution'
        encoded = (directory / 'fixture.json').read_bytes()
        assert sha(encoded) == BASELINE_FIXTURE_SHA256
        if check:
            assert OUTPUT.read_bytes() == expected == encoded, 'Fixture changed or differs from recomputation'
        else:
            with OUTPUT.open('xb') as stream:
                stream.write(encoded)
        summary = {'status': 'checked' if check else 'written', 'targetRoutineRuns': 4,
                   'path': OUTPUT.relative_to(ROOT).as_posix(), 'sha256': sha(encoded),
                   'logs': directory.as_posix()}
        write_new(directory / 'completed.json', summary)
        print(json.dumps(summary, ensure_ascii=False))
    except BaseException as exc:
        write_new(directory / 'supervisor-failure.json', {'status': 'failed', 'error': str(exc),
                                                         'traceback': traceback.format_exc()})
        raise


def main():
    if not __debug__:
        raise RuntimeError('Run without Python optimization; assertions enforce evidence boundaries')
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true',
                        help='Recompute four vectors and compare; never write the tracked fixture')
    parser.add_argument('--run-dir', help='New log directory; existing directories are never overwritten')
    parser.add_argument('--worker', help=argparse.SUPPRESS)
    parser.add_argument('--token', help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.worker:
        assert args.token and args.run_dir and not args.check
        worker(args.worker, args.token, args.run_dir)
    else:
        assert not args.token
        launch(args.check, args.run_dir)


if __name__ == '__main__':
    main()
