"""Execute the original 0x40ed40 save and 0x40f330 load functions.

Only CRT files/allocation and display/audio/resource I/O are stubbed. All record
copies, save/load branches, camera arithmetic and linked-list operations run as
original x86. Map-resource RNG executes the original decorative-delay fragment
in a separate VM, in the order requested by the real load function.
"""
import argparse
import hashlib
import json
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / 'research/tools/python-packages'))
import pefile
from unicorn import Uc, UcError, UC_ARCH_X86, UC_MODE_32, UC_HOOK_CODE
from unicorn.x86_const import *

SOURCE = ROOT / 'research/original/N2Game.exe'
PE = pefile.PE(str(SOURCE))
IMAGE = PE.get_memory_mapped_image()
STOP = 0x30000ff0
MAPS = {m['id']: m for m in json.loads((ROOT / 'framework/data/catalog/maps.json').read_text(encoding='utf8'))['maps']}
KEYS = ['Event', 'NextChip1Row', 'NextChip1Column', 'NextChip2Row', 'NextChip2Column',
        'Map1Row', 'Map2Row', 'Map3Row', 'Map4Row', 'Map1Column', 'Map2Column', 'Map3Column', 'Map4Column']
MAIN_MAPS = ['park', 'park', 'park', 'study', 'study', 'lost', 'social']
TRAVEL_MAPS = ['desert', 'play', 'business', 'acient']


def put(vm, address, value, size=4):
    vm.mem_write(address, (int(value) & ((1 << (8 * size)) - 1)).to_bytes(size, 'little'))


def get(vm, address, size=4, signed=True):
    return int.from_bytes(vm.mem_read(address, size), 'little', signed=signed)


def cstring(vm, address):
    data = bytearray()
    for i in range(8192):
        value = vm.mem_read(address + i, 1)[0]
        if not value:
            return bytes(data)
        data.append(value)
    raise ValueError('unterminated native string')


def new_vm():
    vm = Uc(UC_ARCH_X86, UC_MODE_32)
    vm.mem_map(0, 0x1000)
    vm.mem_map(0x400000, (PE.OPTIONAL_HEADER.SizeOfImage + 4095) & ~4095)
    vm.mem_write(0x400000, IMAGE)
    vm.mem_map(0x10000000, 0x100000)
    vm.mem_map(0x20000000, 0x1000000)
    vm.mem_map(0x30000000, 0x1000)
    vm.reg_write(UC_X86_REG_FPCW, 0x023f)
    return vm


def decoration_draws(map_id, seed):
    vm = new_vm()
    put(vm, 0x4a3f84, seed)
    draws = [0]
    def hook(uc, address, size, _):
        if address == 0x45dec1:
            draws[0] += 1
        elif address == 0x41e880:
            sp = uc.reg_read(UC_X86_REG_ESP)
            target = get(uc, sp, signed=False)
            uc.reg_write(UC_X86_REG_ESP, sp + 12)
            uc.reg_write(UC_X86_REG_EIP, target)
            uc.reg_write(UC_X86_REG_EAX, 0)
    vm.hook_add(UC_HOOK_CODE, hook)
    delays = []
    for i in range(MAPS[map_id]['legacySections']['General']['SpiritCount']['signed'][0]):
        sp = 0x100ff000
        vm.reg_write(UC_X86_REG_ESP, sp)
        vm.reg_write(UC_X86_REG_EBP, 0x20001000)
        vm.reg_write(UC_X86_REG_EBX, 0x20002000)
        vm.reg_write(UC_X86_REG_EDI, 0)
        put(vm, sp + 0x20, i)
        put(vm, sp + 0x128, i + 1)
        vm.emu_start(0x41781d, 0x417862, count=10000)
        assert vm.reg_read(UC_X86_REG_EIP) == 0x417862
        delays.append(get(vm, 0x2000102f))
    return get(vm, 0x4a3f84, signed=False), draws[0], delays


class Machine:
    def __init__(self, seed=2026):
        self.vm = vm = new_vm()
        self.heap = 0x20100000
        self.draws = 0
        self.map_loads = []
        self.written = None
        self.read_bytes = None
        self.filename = None
        self.last_address = None
        vm.hook_add(UC_HOOK_CODE, self.hook)
        put(vm, 0x4a3f84, seed)
        for global_address, object_address in [(0x4b60dc, 0x20000000), (0x4b5f8c, 0x20000100),
                 (0x4b5820, 0x20000200), (0x4b51a8, 0x20000300), (0x4b60e0, 0x20000400),
                 (0x4b6454, 0x20000500), (0x4b640c, 0x20000600)]:
            put(vm, global_address, object_address)
        put(vm, 0x20000348, 640)
        put(vm, 0x2000034c, 480)
        put(vm, 0x20000504, 0x20000700)
        put(vm, 0x20000508, 0x20000800)
        for i in range(4):
            put(vm, 0x4a4c18 + i * 4, 0x20001000 + i * 0x100)
        for address in [0x4144c0, 0x414690, 0x4147d0, 0x414830]:
            self.call(address)
        put(vm, 0x4b64e6, 5, 2)

    def ret(self, args=0, value=0):
        vm = self.vm
        sp = vm.reg_read(UC_X86_REG_ESP)
        vm.reg_write(UC_X86_REG_EIP, get(vm, sp, signed=False))
        vm.reg_write(UC_X86_REG_ESP, sp + 4 + args)
        vm.reg_write(UC_X86_REG_EAX, value & 0xffffffff)

    def arg(self, n):
        return get(self.vm, self.vm.reg_read(UC_X86_REG_ESP) + 4 + n * 4, signed=False)

    def alloc(self, size):
        result = self.heap
        self.heap += (size + 15) & ~15
        if self.heap >= 0x21000000:
            raise RuntimeError('oracle allocation limit')
        return result

    def hook(self, vm, address, size, _):
        self.last_address = address
        if address == 0x45dec1:
            self.draws += 1
        elif address == 0x45d746:
            self.ret(value=self.alloc(self.arg(0)))
        elif address in [0x45d754, 0x45db84]:
            self.ret()
        elif address == 0x45db32:
            out, fmt = self.arg(0), cstring(vm, self.arg(1))
            values = []
            index = 2
            for pos in range(len(fmt) - 1):
                if fmt[pos:pos+2] in [b'%s', b'%d']:
                    value = self.arg(index)
                    values.append(cstring(vm, value) if fmt[pos+1] == ord('s') else struct.unpack('<i', struct.pack('<I', value))[0])
                    index += 1
            formatted = fmt % tuple(values)
            vm.mem_write(out, formatted + b'\0')
            self.ret(value=len(formatted))
        elif address == 0x45dce2:
            self.filename = cstring(vm, self.arg(0)).decode('ascii')
            self.ret(value=1)
        elif address == 0x45e00e:
            length = self.arg(1) * self.arg(2)
            assert length == 7980
            self.written = bytes(vm.mem_read(self.arg(0), length))
            self.ret(value=self.arg(2))
        elif address == 0x45dbda:
            assert self.read_bytes is not None and self.arg(1) * self.arg(2) == len(self.read_bytes) == 7980
            vm.mem_write(self.arg(0), self.read_bytes)
            self.ret(value=self.arg(2))
        elif address == 0x417d60:
            path = cstring(vm, self.arg(0)).decode('ascii').replace('\\', '/')
            map_id = next((name for name in MAPS if f'/{name}/' in '/' + path), None)
            if map_id is None:
                raise ValueError(f'unknown original map request {path!r}')
            seed = get(vm, 0x4a3f84, signed=False)
            rng, count, delays = decoration_draws(map_id, seed)
            put(vm, 0x4a3f84, rng)
            self.draws += count
            self.map_loads.append({'mapId': map_id, 'seed': seed, 'rngState': rng, 'rngDraws': count, 'delaysMs': delays})
            self.ret(value=1)
        elif address in [0x413c00, 0x45a300, 0x41e490]:
            self.ret(value=vm.reg_read(UC_X86_REG_ECX))
        elif address in [0x458ef0, 0x414180, 0x41f570, 0x4585a0, 0x45a370]:
            self.ret(4)
        elif address in [0x413cb0, 0x45b0f0, 0x45a330]:
            self.ret(8)
        elif address == 0x459640:
            self.ret(12)
        elif address == 0x41e500:
            self.ret(16)
        elif address in [0x456c20, 0x4544f0, 0x401000, 0x45b2d0, 0x45a310,
                          0x414620, 0x413c20, 0x41e4c0, 0x419fa0, 0x408120, 0x410030]:
            self.ret()

    def call(self, address, args=(), this=None):
        vm = self.vm
        sp = 0x100ff000
        put(vm, sp, STOP)
        for i, value in enumerate(args):
            put(vm, sp + 4 + i * 4, value)
        vm.reg_write(UC_X86_REG_ESP, sp)
        if this is not None:
            vm.reg_write(UC_X86_REG_ECX, this)
        try:
            vm.emu_start(address, STOP, count=2000000)
        except UcError as exc:
            raise RuntimeError(f'{hex(address)} stopped at {hex(self.last_address)}: {exc}') from exc
        assert vm.reg_read(UC_X86_REG_EIP) == STOP, hex(vm.reg_read(UC_X86_REG_EIP))
        return vm.reg_read(UC_X86_REG_EAX)

    def write_position(self, map_id, pointer, globals_):
        m = MAPS[map_id]
        row, col = m['start']['row'], m['start']['column']
        section = m['legacySections'][f'Chip_{row}_{col}']
        for i, key in enumerate(KEYS):
            put(self.vm, pointer + i * 4, section[key]['signed'][0])
        facing = 2
        for address, value in zip(globals_, [facing, row, col]):
            put(self.vm, address, value)
        return {'mapId': map_id, 'row': row, 'column': col, 'facing': facing}

    def configure(self, stage=2, travel=None, rich=False):
        vm = self.vm
        vm.mem_write(0x4b6478, ('原版测试' if not rich else '邓小雨').encode('gbk') + b'\0')
        put(vm, 0x4b6498, int(rich), 2)
        put(vm, 0x4b649e, stage, 2)
        put(vm, 0x4b64a0, stage, 2)
        put(vm, 0x4b64a8, 8, 2)
        put(vm, 0x4b64aa, 57, 2)
        put(vm, 0x4b64e8, 0)
        put(vm, 0x4b64ac, int(travel is not None))
        map_id = travel or MAIN_MAPS[stage]
        position = self.write_position(map_id, 0x20000000, [0x4b5160, 0x4b61ac, 0x4b5f5c])
        # Exercise signed camera chunks and nonzero remainder via real arithmetic.
        self.call(0x45b450, [-125, 721], this=0x20000300)
        if travel:
            self.write_position(MAIN_MAPS[stage], 0x20000100, [0x4b5818, 0x4b60d8, 0x4b5f88])
            put(vm, 0x4b51ac, TRAVEL_MAPS.index(travel))
            put(vm, 0x4b5edc, 512)
            put(vm, 0x4b5ed8, -43)
        if stage >= 3:
            self.write_position('study', 0x20000200, [0x4b5ee0, 0x4b581c, 0x4b51b0])
            put(vm, 0x4b51a4, 23)
            put(vm, 0x4b51a0, 456)
        for i, point in enumerate(MAPS[map_id]['coordinateIndex'][:5]):
            put(vm, 0x4b653c + i * 4, point['row'])
            put(vm, 0x4b6554 + i * 4, point['column'])
        if rich:
            put(vm, 0x4b64a2, 3, 2)
            put(vm, 0x4b64a6, 2, 2)
            put(vm, 0x4b648a, 123456)
            put(vm, 0x4b64e6, 12, 2)
            put(vm, 0x4b64c0, 3, 2)
            put(vm, 0x4b64d6, 2, 2)
            put(vm, 0x4b657c, 1, 1)
            put(vm, 0x4b6550, 67)
            put(vm, 0x4b61b8, 2, 2)
            for i, (year, career, rank) in enumerate([(2024, 3, 1), (2025, 3, 2)]):
                for base, value in [(0x4b61ba, year), (0x4b6280, career), (0x4b6346, rank)]:
                    put(vm, base + i * 2, value, 2)
            for i in range(25): put(vm, 0x4b6458 + i, 1 + i % 5, 1)
            for i in range(26): put(vm, 0x4b6508 + i * 2, i % 4, 2)
            for i in range(18):
                put(vm, 0x4b9ed4 + i * 2, 1, 1)
                put(vm, 0x4b9ed5 + i * 2, i % 5, 1)
            for i in range(10):
                put(vm, 0x47ad64 + i * 4, i, 2)
                put(vm, 0x47ad66 + i * 4, i % 5, 2)
            for i in range(6): put(vm, 0x47ad94 + i, i, 1)
            for i in range(13): put(vm, 0x4b9ef8 + i * 2, i, 2)
            for i in range(27): put(vm, 0x4b9f14 + i * 2, i % 4, 2)
            for i in range(8):
                put(vm, 0x47ad8c + i, i, 1)
                put(vm, 0x47ad9c + i, 7 - i, 1)
            put(vm, 0x47ada4, 2, 1)
            put(vm, 0x47ada5, 4, 1)
            put(vm, 0x47ad5c, 2, 1)
            put(vm, 0x4b9ecd, 7, 1)
            put(vm, 0x4b6ac8, 8, 2)
            for address, value in [(0x4b9ecc, 2), (0x4b9ece, 2), (0x4b9ecf, 2), (0x4b9ed0, 1), (0x4b9f4a, 3), (0x4b9f4b, 2)]:
                put(vm, address, value, 1)
            for address in [0x47ad54, 0x47ad58, 0x47ad60]: put(vm, address, 0)
            for i in range(15):
                for base, value in [(0x4b9f4c, 10 + i), (0x4b9f6c, i), (0x4b9f8c, i % 10)]:
                    put(vm, base + i * 2, value, 2)
                put(vm, 0x4b6a86 + i * 4, i % 10, 2)
            for i in [0, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]:
                self.call(0x419320, [2020 + i], this=0x4b6410 + i * 4)
        return {'stage': stage, 'travel': travel, 'rich': rich, 'position': position, 'camera': [-125, 721]}

    def snapshot(self):
        vm = self.vm
        node = get(vm, 0x4b60dc, signed=False)
        obj = get(vm, 0x4b51a8, signed=False)
        history = []
        for i in range(16):
            count = self.call(0x4193a0, this=0x4b6410 + i * 4)
            history.append([self.call(0x419370, [j], this=0x4b6410 + i * 4) for j in range(count)])
        return {'playerHex': bytes(vm.mem_read(0x4b6478, 124)).hex(),
                'skillsHex': bytes(vm.mem_read(0x4b6508, 52)).hex(),
                'node': [get(vm, node + i * 4) for i in range(13)],
                'camera': [get(vm, obj + 0x60) * get(vm, obj + 0x48) + get(vm, obj + 0x68),
                           get(vm, obj + 0x64) * get(vm, obj + 0x4c) + get(vm, obj + 0x6c)],
                'facing': get(vm, 0x4b5160), 'row': get(vm, 0x4b61ac), 'column': get(vm, 0x4b5f5c),
                'lifeHistory': history, 'cardCount': get(vm, 0x4ba7c6, 2),
                'rngState': get(vm, 0x4a3f84, signed=False), 'rngDraws': self.draws,
                'mapLoads': self.map_loads}

    def save(self, slot=0):
        self.written = None
        assert self.call(0x40ed40, [slot]) == 1
        assert self.written is not None
        return self.written

    def load(self, record, slot=0):
        self.read_bytes = record
        put(self.vm, 0x4ba7c6, 5, 2)
        assert self.call(0x40f330, [slot, 0, 0]) == 1
        return self.snapshot()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check-native', type=Path, help='run the real original loader on a Rust-exported .n2')
    parser.add_argument('--check-native-dir', type=Path, help='validate every Rust-exported .n2 in a directory')
    args = parser.parse_args()
    if args.check_native_dir:
        files = sorted(args.check_native_dir.glob('*.n2'))
        assert files, 'no native files to check'
        reports = []
        for path in files:
            record = path.read_bytes()
            machine = Machine(73421)
            result = machine.load(record)
            assert machine.save() == record, f'{path.name}: real loader/save changed bytes'
            assert result['cardCount'] == 0
            reports.append({'file': path.name, 'sha256': hashlib.sha256(record).hexdigest(), 'bytes': len(record), 'rngAfter': result['rngState'], 'rngDraws': result['rngDraws'], 'cardCount': result['cardCount'], 'roundTripExact': True})
            print(f'Original loader verified Rust export {path.name}: 7980 bytes, {result["rngDraws"]} RNG draws')
        (args.check_native_dir / 'verification.json').write_text(json.dumps({'sourceSha256': hashlib.sha256(SOURCE.read_bytes()).hexdigest(), 'cases': reports}, ensure_ascii=False, indent=2) + '\n', encoding='utf8')
        return
    if args.check_native:
        record = args.check_native.read_bytes()
        machine = Machine(73421)
        result = machine.load(record)
        result['resavedHex'] = machine.save().hex()
        result['roundTripExact'] = bytes.fromhex(result['resavedHex']) == record
        print(json.dumps(result, ensure_ascii=False))
        return
    cases = []
    configs = [(f'stage-{stage}', stage, None, False) for stage in range(7)]
    configs += [(f'travel-{travel}', 4, travel, False) for travel in TRAVEL_MAPS]
    configs += [('adult-rich', 6, None, True), ('travel-rich', 6, 'business', True), ('short-name-padding', 2, None, False)]
    for index, (name, stage, travel, rich) in enumerate(configs):
        original = Machine(100 + index)
        inputs = original.configure(stage, travel, rich)
        if name == 'short-name-padding':
            # Original strcpy preserves trailing bytes from the prior longer name.
            original.vm.mem_write(0x4b6478, b'A\0')
        before = original.snapshot()
        record = original.save(index % 8)
        seed = 73421 + index
        target = Machine(seed)
        after = target.load(record, index % 8)
        resaved = target.save(index % 8)
        assert resaved == record, f'{name}: original save/load/save changed {[i for i,(a,b) in enumerate(zip(record,resaved)) if a!=b][:30]}'
        assert after['cardCount'] == 0
        cases.append({'name': name, 'input': inputs, 'beforeSave': before,
                      'bytesHex': record.hex(), 'afterLoad': after, 'rngBefore': seed,
                      'rngAfter': after['rngState'], 'originalRoundTripExact': True})
        print(f'Validated {name}: {len(record)} bytes, {after["rngDraws"]} load RNG draws')
    result = {'sourceSha256': hashlib.sha256(SOURCE.read_bytes()).hexdigest(), 'formatVersion': 1,
              'method': 'Actual x86 save 0x40ed40 and load 0x40f330 run to return. Only CRT file/allocation and graphics/audio/resource calls are stubbed. Original linked-list and camera routines execute. Map decorative RNG uses actual 0x41781d..0x417862 instructions per resource, retaining original loader call ordering. Every record passes original save/load/save exact equality.',
              'cases': cases}
    (ROOT / 'tests/fixtures/original-save.json').write_text(json.dumps(result, ensure_ascii=False, indent=2) + '\n', encoding='utf8')


if __name__ == '__main__':
    main()
