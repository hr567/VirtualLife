"""Recompute two bounded original career-transformation audio vectors.

The complete 00419740 routine and original sound wrappers execute. Graphics,
actor rebuild, audio resource factory and COM are controlled boundaries. No
original GUI, physical audio, domain career selection or raster pixels run.
Default generation refuses overwrite; --check independently recomputes both
vectors. --stage supports the one-shot development/generate/check audit budget.
Every attempt retains exclusive logs, including partial events on failure.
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
OUTPUT = ROOT / 'tests/fixtures/original-career-audio.json'
AUDIT = ROOT / 'output/audit33/native'
LOGS = ROOT / 'output/native-career-audio'
ENTRY = 0x419740
SOUND = 'install/wav/yy12.wav'
ANIMATION = 'install/ani/light03.flc'
MAX_STAGE_BYTES = 8 * 1024 * 1024
CASES = [
    {'name': 'male-stage6-career0-to1-facing0', 'stage': 6, 'sex': 0,
     'beforeCareer': 0, 'afterCareer': 1, 'facing': 0},
    {'name': 'female-stage6-career3-to4-facing3', 'stage': 6, 'sex': 1,
     'beforeCareer': 3, 'afterCareer': 4, 'facing': 3},
]
PINS = {'assets/catalog/maps.json': '943f74824357b164ea9d94404db61ea206016a82274614a4885bcd0481bb5154',
 'assets/catalog/native-shell.json': 'c6c92c391a3ebd7c8bb5a6ae6b17fce6c67f00717ddcfc8662e64ebf1d66b431',
 'assets/game/objects/2d/2d9ed8537119588adee18625d0989cc57e0000bf9f60fc0f36b652c64d3a9015.wav': '2d9ed8537119588adee18625d0989cc57e0000bf9f60fc0f36b652c64d3a9015',
 'assets/game/objects/3d/3dcbb3aca001a7c2998bd8ad6c0aa9f62c57dc58039aa394433d8e66bbf34020.flc': '3dcbb3aca001a7c2998bd8ad6c0aa9f62c57dc58039aa394433d8e66bbf34020',
 'assets/game/objects/58/58753f4dbded4b3f6463d5baaa518f34cc7e5935934eb56f3ef5212b5762c8bb.flc': '58753f4dbded4b3f6463d5baaa518f34cc7e5935934eb56f3ef5212b5762c8bb',
 'assets/game/objects/81/81b50e0579a1ca2f4783e9d6ea385cb5f4f06e2d241671644e43c9c5418c0a9d.flc': '81b50e0579a1ca2f4783e9d6ea385cb5f4f06e2d241671644e43c9c5418c0a9d',
 'assets/game/objects/c7/c7e3e5efcb9ffc746cfaaf5450a5fcf6f75847c44a0cb1f773ff5410f9924ae6.flc': 'c7e3e5efcb9ffc746cfaaf5450a5fcf6f75847c44a0cb1f773ff5410f9924ae6',
 'assets/game/objects/d4/d4def260d9b5923794ab8d20b9bb235a8a0334f73b656cde7a5dbfb2248ea290.flc': 'd4def260d9b5923794ab8d20b9bb235a8a0334f73b656cde7a5dbfb2248ea290',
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
 'tests/tools/original/original-save-vectors.py': 'ad52aa177ba39cd1d10c56f1128cdeee056079d92e708a2c4ef2b3fdd0f9e107'}
LIMITS = [
    'Controlled original instruction execution, not original GUI or physical audio.',
    'Audio factory and COM are inert; no PCM is loaded or played by the original device.',
    'Old actor drawable is preloaded; 00401000 rebuild is controlled using pinned PE resource tables.',
    'Map background, bitmap capture, palette copy, FLIC loading/drawing and HUD rebuild are controlled.',
    'Map decoration counts are zero; no natural gameplay career-selection route is executed.',
    'Clock remains zero: the routine has no Sleep/GetTickCount/audio-completion wait on this path.',
    'native-shell comparison is a static metadata projection, not an older complete execution trace.',
]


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
    assert PINS, 'Source pins have not been prepared'
    rows = []
    for name, expected in PINS.items():
        data = source_path(name).read_bytes()
        assert sha(data) == expected, f'Changed source or resource: {name}'
        rows.append({'path': name, 'bytes': len(data), 'sha256': expected})
    return rows


def load_observer():
    spec = importlib.util.spec_from_file_location('career_graphics', ROOT / 'tests/tools/original/export-native-map-events.py')
    old = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(old)
    return old


def actor_resource(old, case, career):
    """Static table projection of 00401000, not an executed actor rebuild."""
    pe = old.o.PE
    index = case['sex'] * 31 + case['stage'] + career
    assert 0 <= index < 62
    pointer = int.from_bytes(pe.get_data(0x477448 - 0x400000 + index * 4, 4), 'little')
    prefix = pe.get_string_at_rva(pointer - 0x400000).decode('ascii')
    pointer = int.from_bytes(pe.get_data(0x472060 - 0x400000 + case['facing'] * 4, 4), 'little')
    suffix = bytearray(pe.get_string_at_rva(pointer - 0x400000))
    suffix[:3] = bytes([ord('w') if case['sex'] else ord('m')]) + prefix[9:11].encode('ascii')
    return old.resource(prefix + suffix.decode('ascii'))


def anchors(old):
    rows = []
    for label, address, expected in [
        ('playBeforeFirstSubmit', 0x419849, 'e8220b0400'),
        ('initialSubmit', 0x4199EB, 'e830d20300'),
        ('actorRebuild', 0x419AB0, 'e84b75feff'),
        ('finalSubmit', 0x419CB2, 'e869cf0300'),
        ('terminalStop', 0x419CB9, 'e822070400'),
        ('release', 0x419CDF, 'e82c060400'),
        ('playInternalStop', 0x45A397, 'e844000000'),
    ]:
        actual = old.o.PE.get_data(address - 0x400000, len(expected) // 2)
        assert actual.hex() == expected, (label, actual.hex())
        rows.append({'label': label, 'address': address, 'bytesHex': expected})
    return rows


def definitions(old):
    o = old.o
    from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_ECX, UC_X86_REG_ESP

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
            self.constructors = []
            self.coverage = {}
            self.captures = []
            self.capture = None
            self.rebuilt = False
            self.palette = None
            self.bitmap = None
            self.animation = None
            super().__init__()
            self.vtable = 0x200F2000
            for slot in range(25):
                o.put(self.vm, self.vtable + slot * 4, 0x30000500 + slot * 16)
            self.device = 0x200F9000
            self.device_handle = 0x200F9100
            o.put(self.vm, self.device, self.device_handle)
            o.put(self.vm, 0x4B61B0, self.device)
            for address, value, width in [(0x4A34B0, 1, 4), (0x4A4F58, 1, 4),
                                         (0x4767DC, 0, 4), (0x4B649E, case['stage'], 2),
                                         (0x4B6498, case['sex'], 2), (0x4B64A2, case['afterCareer'], 2),
                                         (0x4B5160, case['facing'], 4)]:
                o.put(self.vm, address, value, width)
            map_objects = o.get(self.vm, 0x4B60E0, signed=False)
            o.put(self.vm, map_objects + 0x20, 0)
            o.put(self.vm, map_objects + 0x24, 0)
            self.actor = o.get(self.vm, 0x4A4C18 + case['facing'] * 4, signed=False)
            self.install_actor(case['beforeCareer'])
            self.bitmap_vtable = 0x200F7000
            o.put(self.vm, self.bitmap_vtable + 4, 0x30000700)
            self.recording = True

        def install_actor(self, career):
            resource = actor_resource(old, self.case, career)
            metadata = old.media(resource)
            self.objects[self.actor] = {'resource': resource, 'x': 220, 'y': 96,
                                        'width': metadata['width'], 'height': metadata['height'],
                                        'frameCount': metadata['frames'], 'frame': 0,
                                        'career': career, 'sex': self.case['sex'], 'facing': self.case['facing']}
            for offset, value in [(0xC, 220), (0x10, 96), (0x14, metadata['width']),
                                  (0x18, metadata['height']), (0x1C, 0), (0x24, metadata['frames'])]:
                o.put(self.vm, self.actor + offset, value)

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
            assert len(self.frames) <= 100, 'Frame limit'
            obj = vm.reg_read(UC_X86_REG_ECX)
            native = ENTRY <= address < 0x419D12 or 0x45A300 <= address < 0x45A413
            if native:
                raw = bytes(vm.mem_read(address, size))
                assert raw == o.PE.get_data(address - 0x400000, size), 'Native bytes differ from pinned EXE'
                self.coverage.setdefault(address, {'address': address, 'bytesHex': raw.hex(), 'count': 0})['count'] += 1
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
                    assert self.arg(0) == self.device and name == SOUND
                    self.audio[obj] = name
                    fields.update(resource=name, device=self.arg(0))
                elif method == 'Play':
                    assert self.arg(0) == 0, 'Unplanned looping sound'
                    fields['argument'] = self.arg(0)
                if method not in ['Constructor', 'Load']:
                    fields.update(buffer=self.bindings[obj], resource=self.audio[obj])
                self.stack.append({'method': method, 'object': obj})
                self.event('wrapperEntry', **fields)
                return
            if address in exits:
                entry = self.stack.pop()
                assert entry['method'] == exits[address]
                words = self.words(entry['object'])
                method = entry['method']
                if method in ['Constructor', 'Release']:
                    assert words == [0, 0, 0]
                elif method == 'Load':
                    assert words == [self.device, self.bindings[entry['object']], 0]
                else:
                    assert words[2] == (1 if method == 'Play' else 0)
                self.event('wrapperReturn', address=address, **entry, objectWords=words,
                           eax=vm.reg_read(UC_X86_REG_EAX))
                return
            if address == 0x45D450:
                assert self.stack[-1]['method'] == 'Load'
                owner = self.stack[-1]['object']
                name = old.resource(o.cstring(vm, self.arg(1)).decode('ascii'))
                assert self.arg(0) == self.device_handle and name == SOUND
                assert owner not in self.bindings
                buffer = 0x200F3000 + len(self.bindings) * 0x100
                self.bindings[owner] = buffer
                o.put(vm, buffer, self.vtable)
                self.event('controlledFactory', address=address, object=owner, resource=name,
                           deviceHandle=self.arg(0), buffer=buffer, controlledReturn=buffer)
                self.ret(value=buffer)
                return
            if 0x30000500 <= address < 0x30000690 and (address - 0x30000500) % 16 == 0:
                slot = (address - 0x30000500) // 16
                assert slot in [2, 12, 18], ('Unexpected COM method', slot)
                method = {2: 'Release', 12: 'Play', 18: 'Stop'}[slot]
                owner = self.stack[-1]['object']
                assert self.stack[-1]['method'] == method and self.arg(0) == self.bindings[owner]
                arguments = [self.arg(i) for i in range(1, 4)] if slot == 12 else []
                assert not arguments or arguments == [0, 0, 0]
                self.event('COM', method=method, slot=slot, object=owner, buffer=self.arg(0),
                           resource=self.audio[owner], arguments=arguments, controlledReturn=0,
                           callerReturn=self.return_address())
                self.ret(16 if slot == 12 else 4, value=0)
                return
            if address == 0x458800:
                assert self.bitmap is None
                assert [self.arg(i) for i in range(4)] == [0x20000500, 640, 480, 0]
                self.bitmap = obj
                o.put(vm, obj, self.bitmap_vtable)
                o.put(vm, obj + 4, 640)
                o.put(vm, obj + 8, 480)
                self.event('controlledBitmapCreate', address=address, object=obj, size=[640, 480])
                self.ret(16, value=obj)
                return
            if address == 0x45B4C0:
                assert self.arg(0) == self.bitmap and len(self.captures) < 2
                assert self.rebuilt == (len(self.captures) == 1)
                self.capture = {'index': len(self.captures), 'mapObject': obj,
                                'destination': self.bitmap, 'layers': []}
                self.captures.append(self.capture)
                self.event('controlledCaptureBegin', address=address, captureIndex=self.capture['index'],
                           object=obj, destination=self.bitmap, callerReturn=self.return_address())
                self.ret(4)
                return
            if address == 0x401000:
                assert not self.rebuilt and len(self.frames) == 36
                assert [self.arg(0), self.arg(1)] == [self.case['stage'], self.case['afterCareer']]
                before = self.objects[self.actor].copy()
                self.install_actor(self.case['afterCareer'])
                self.rebuilt = True
                self.event('controlledActorRebuild', address=address, arguments=[self.arg(0), self.arg(1)],
                           before=before, after=self.objects[self.actor].copy(),
                           callerReturn=self.return_address())
                self.ret()  # cdecl: original caller removes both arguments.
                return
            if address == 0x458550:
                destination = self.arg(0)
                row = self.objects[obj].copy()
                row.update(frame=o.get(vm, obj + 0x1C), x=o.get(vm, obj + 0xC), y=o.get(vm, obj + 0x10))
                if destination == self.bitmap:
                    assert obj == self.actor and self.capture is not None
                    self.capture['layers'].append(row)
                    self.event('controlledCaptureActor', address=address, object=obj, captureIndex=self.capture['index'], layer=row)
                else:
                    assert destination == 0x20000800 and obj == self.animation
                    self.layers.append(row)
                    self.event('controlledAnimationDraw', address=address, object=obj, layer=row)
                self.ret(4)
                return
            if address == 0x30000700:
                assert obj == self.bitmap and [self.arg(i) for i in range(3)] == [0, 0, 0x20000800]
                assert self.capture is not None and len(self.capture['layers']) == 1 and not self.layers
                self.layers = [dict(layer, captured=True) for layer in self.capture['layers']]
                self.event('controlledCaptureBlit', object=obj, captureIndex=self.capture['index'], callerReturn=self.return_address())
                self.ret(12)
                return
            if address == 0x4582D0:
                assert self.animation is None
                self.animation = obj
                super().hook(vm, address, size, data)
                assert self.objects[obj]['resource'] == ANIMATION
                self.event('controlledAnimationLoad', address=address, object=obj, resource=self.objects[obj].copy())
                return
            if address == 0x4585A0:
                assert obj == self.animation
                self.event('controlledAnimationFrame', address=address, object=obj, frame=self.arg(0))
                return super().hook(vm, address, size, data)
            if address == 0x456DD0:
                assert self.arg(0) == self.animation and [self.arg(1), self.arg(2)] == [222, 254]
                self.palette = {'first': self.arg(1), 'last': self.arg(2)}
                self.event('controlledPaletteCopy', address=address, object=obj, animation=self.animation, **self.palette)
                self.ret(12)
                return
            if address == 0x456C20:
                assert len(self.frames) < 100 and self.capture is not None
                frame = {'index': len(self.frames), 'at': self.clock, 'captureIndex': self.capture['index'],
                         'layers': self.layers.copy(), 'paletteRange': self.palette}
                self.event('submitFrame', address=address, callerReturn=self.return_address(), frame=frame)
                self.frames.append(frame)
                self.layers = []
                self.ret()
                return
            if address == 0x408120:
                self.event('controlledHudRebuild', address=address, callerReturn=self.return_address())
                self.ret()
                return
            if address in [0x4584F0, 0x458860]:
                assert obj == (self.animation if address == 0x4584F0 else self.bitmap)
                self.event('controlledGraphicsDestroy', address=address, object=obj)
                self.ret()
                return
            if address in [0x45D746, 0x45D754, 0x458760]:
                return super().hook(vm, address, size, data)
            if address == ENTRY:
                self.event('routineEntry', address=address)
            elif address == 0x419D11:
                self.event('routineReturn', address=address)
            if native:
                return
            raise AssertionError(('Unplanned native or controlled boundary', hex(address)))

    return Probe


def validate(probe, old, catalog):
    assert not probe.stack and len(probe.constructors) == 1
    entries = [row for row in probe.calls if row['kind'] == 'wrapperEntry']
    assert [row['method'] for row in entries] == ['Constructor', 'Load', 'Play', 'Stop', 'Stop', 'Release']
    assert [row['callerReturn'] for row in entries] == [0x419819, 0x41983A, 0x41984E, 0x45A39C, 0x419CBE, 0x419CE4]
    assert [row['submittedFrames'] for row in entries] == [0, 0, 0, 0, 74, 74]
    assert [row['parentWrapper'] for row in entries] == [None, None, None, 'Play', None, None]
    com = [row for row in probe.calls if row['kind'] == 'COM']
    assert [row['method'] for row in com] == ['Stop', 'Play', 'Stop', 'Release']
    assert len(probe.frames) == 74 and len(probe.captures) == 2 and probe.rebuilt
    assert [len(frame['layers']) for frame in probe.frames] == [1] + [2] * 72 + [1]
    assert [frame['captureIndex'] for frame in probe.frames] == [0] * 36 + [1] * 38
    assert [frame['layers'][-1]['frame'] for frame in probe.frames[1:73]] == list(range(72))
    assert all(frame['layers'][0]['career'] == probe.case['beforeCareer'] for frame in probe.frames[:36])
    assert all(frame['layers'][0]['career'] == probe.case['afterCareer'] for frame in probe.frames[36:])
    assert probe.frames[0]['paletteRange'] is None
    assert all(frame['paletteRange'] == {'first': 222, 'last': 254} for frame in probe.frames[1:])
    assert all(frame['at'] == 0 for frame in probe.frames) and probe.clock == 0
    assert len(probe.resources) == 1
    animation = probe.resources[0]
    keys = ['resource', 'x', 'y', 'width', 'height', 'frameCount']
    projection = {'animation': {key: animation[key] for key in keys}, 'sound': SOUND,
                  'frames': len(probe.frames) - 2, 'switchFrame': 35, 'paletteRange': probe.palette}
    expected = {'animation': {key: catalog['animation'][key] for key in keys}, 'sound': catalog['sound'],
                'frames': catalog['frames'], 'switchFrame': catalog['switchFrame'],
                'paletteRange': {key: catalog['paletteRange'][key] for key in ['first', 'last']}}
    assert projection == expected, 'Static native-shell projection differs'
    assert probe.calls[-1]['kind'] == 'routineReturn'
    for address in [ENTRY, 0x4199EB, 0x419A95, 0x419AB0, 0x419C8D, 0x419CB2, 0x419D11,
                    0x45A304, 0x45A35D, 0x45A3CD, 0x45A403, 0x45A31D]:
        assert address in probe.coverage, ('Missing native instruction', hex(address))
    return {'case': probe.case, 'entry': ENTRY, 'staticCatalogProjectionExact': True,
            'staticProjection': projection, 'captures': probe.captures, 'frames': probe.frames,
            'calls': probe.calls, 'finalClock': probe.clock,
            'nativeInstructionsIncludingMachineInitialization': probe.instructions,
            'executedNativeInstructions': [probe.coverage[key] for key in sorted(probe.coverage)]}


def worker(run_name, token, run_directory):
    assert len(run_name) == 32 and all(character in '0123456789abcdef' for character in run_name)
    directory = Path(run_directory).resolve()
    started = json.loads((directory / 'started.json').read_text(encoding='utf8'))
    assert started['token'] == token and started['runName'] == run_name
    assert not (directory / 'result.json').exists()
    rows = []
    current = None
    probe = None
    started_cases = 0
    try:
        sources = pin_sources()
        old = load_observer()
        static_anchors = anchors(old)
        Probe = definitions(old)
        catalog = json.loads((ROOT / 'framework/data/catalog/native-shell.json').read_text(encoding='utf8'))['transformation']
        for case in CASES:
            current = case['name']
            probe = None
            with (directory / f'{current}.events.jsonl').open('xb') as journal:
                probe = Probe(case, journal)
                started_cases += 1
                probe.event('targetDispatch', address=ENTRY, case=case)
                probe.call(ENTRY)
                assert time.monotonic() < probe.deadline, 'Per-vector time limit'
                row = validate(probe, old, catalog)
                write_new(directory / f'{current}.json', row)
                rows.append(row)
        assert pin_sources() == sources
        fixture = {'schema': 1, 'method': __doc__, 'cases': rows, 'anchors': static_anchors,
                   'sourcePinsSha256': sha(encode(PINS)), 'limits': LIMITS}
        write_new(directory / 'fixture.json', fixture)
        write_new(directory / 'result.json', {'status': 'recomputed', 'targetRoutineRuns': started_cases,
                                              'fixtureSha256': sha(encode(fixture))})
    except BaseException as exc:
        failure = {'status': 'failed', 'currentVector': current, 'completedVectors': len(rows),
                   'startedTargetRoutineRuns': started_cases, 'error': str(exc), 'traceback': traceback.format_exc()}
        if probe is not None:
            failure.update(lastAddress=probe.last_address, instructionCount=probe.instructions,
                           eip=probe.vm.reg_read(old.o.UC_X86_REG_EIP))
        write_new(directory / 'failure.json', failure)
        raise


def launch(check=False, stage=None, run_directory=None):
    if stage:
        assert not check and run_directory is None
        directory = AUDIT / 'runs' / stage
        previous = {'generate': 'development', 'check': 'generate'}.get(stage)
        if previous:
            prior = AUDIT / 'runs' / previous
            completed = json.loads((prior / 'completed.json').read_text(encoding='utf8'))
            assert completed['targetRoutineRuns'] == 2
            assert (prior / 'snapshot-runner.py').read_bytes() == Path(__file__).read_bytes(), 'Runner changed between stages'
        check = stage == 'check'
    else:
        directory = Path(run_directory).resolve() if run_directory else LOGS / uuid.uuid4().hex
    if check:
        expected = OUTPUT.read_bytes()
    else:
        if OUTPUT.exists():
            raise FileExistsError(f'Refusing to overwrite {OUTPUT}; use --check to verify it')
        expected = None
    directory.mkdir(parents=True)
    run_name = uuid.uuid4().hex
    token = str(uuid.uuid4())
    source = Path(__file__).read_bytes()
    with (directory / 'snapshot-runner.py').open('xb') as stream:
        stream.write(source)
    write_new(directory / 'started.json', {'runName': run_name, 'token': token, 'parentPid': os.getpid(),
                                          'startedAtUtc': datetime.now(timezone.utc).isoformat(),
                                          'mode': stage or ('check' if check else 'generate'),
                                          'maxTargetRuns': 2, 'timeoutSeconds': 60})
    print(f'Native evidence logs: {directory}', flush=True)
    try:
        sources = pin_sources()
        interpreter = Path(sys.executable).resolve()
        write_new(directory / 'provenance.json', {
            'runner': {'path': Path(__file__).resolve().relative_to(ROOT).as_posix(), 'sha256': sha(source)},
            'interpreter': {'path': str(interpreter), 'sha256': sha(interpreter.read_bytes())},
            'sources': sources, 'cases': CASES, 'limits': LIMITS,
        })
        with (directory / 'worker.stdout.txt').open('xb') as stdout, (directory / 'worker.stderr.txt').open('xb') as stderr:
            result = subprocess.run([sys.executable, '-B', str(Path(__file__).resolve()),
                                     '--worker', run_name, '--token', token, '--run-dir', str(directory)],
                                    cwd=str(ROOT), stdin=subprocess.DEVNULL, stdout=stdout, stderr=stderr,
                                    timeout=60, creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        assert result.returncode == 0, f'Worker failed: {result.returncode}; see retained logs'
        assert pin_sources() == sources
        assert Path(__file__).read_bytes() == source, 'Runner changed during execution'
        encoded = (directory / 'fixture.json').read_bytes()
        if stage in ['generate', 'check']:
            assert encoded == (AUDIT / 'runs' / ('development' if stage == 'generate' else 'generate') / 'fixture.json').read_bytes(), 'Independent stage differs'
        if check:
            assert OUTPUT.read_bytes() == expected == encoded, 'Fixture changed or differs from recomputation'
        elif stage != 'development':
            with OUTPUT.open('xb') as stream:
                stream.write(encoded)
        summary = {'status': 'checked' if check else ('development' if stage == 'development' else 'written'),
                   'targetRoutineRuns': 2, 'path': OUTPUT.relative_to(ROOT).as_posix(),
                   'sha256': sha(encoded), 'logs': directory.as_posix()}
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
    parser.add_argument('--check', action='store_true', help='Recompute two vectors and compare; never write the tracked fixture')
    parser.add_argument('--stage', choices=['development', 'generate', 'check'], help='One-shot audit stage; never retries')
    parser.add_argument('--run-dir', help='New exclusive log directory for portable generation/check')
    parser.add_argument('--worker', help=argparse.SUPPRESS)
    parser.add_argument('--token', help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.worker:
        assert args.token and args.run_dir and not args.check and not args.stage
        worker(args.worker, args.token, args.run_dir)
    else:
        assert not args.token
        launch(args.check, args.stage, args.run_dir)


if __name__ == '__main__':
    main()
