"""Execute the original nine-slot map cache in an isolated x86 emulator.

Usage: python tests/tools/original/export-original-map-cache.py [--check]
Requires Unicorn and pefile, also searched in research/tools/python-packages.
No original process, GUI, DirectDraw object, or display-mode change is started.
Only allocation, bitmap construction/destruction, itoa and sprintf are hooked.
All cache-slot expectations come from the original instructions, not a Python
implementation of the cache. Bitmap hooks record construction context only.
"""
import argparse
import hashlib
import json
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
import sys
sys.path.insert(0, str(ROOT / 'tools/resources'))
from source_paths import source_path
sys.path.insert(0, str(ROOT / 'research/tools/python-packages'))
import pefile
from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_ECX, UC_X86_REG_EFLAGS, UC_X86_REG_EIP, UC_X86_REG_ESP

SOURCE = ROOT / 'research/original/N2Game.exe'
OUTPUT = ROOT / 'tests/fixtures/original-map-cache.json'
BINARY = SOURCE.read_bytes()
digest = lambda data: hashlib.sha256(data).hexdigest()
assert digest(BINARY) == 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0', 'Unexpected original PE'
PE = pefile.PE(data=BINARY)
BASE = PE.OPTIONAL_HEADER.ImageBase
assert BASE == 0x400000

CACHE, DD, REQUEST, PREFIX = 0x10000000, 0x10001000, 0x10002000, 0x10003000
STACK, HEAP, STOP = 0x11000000, 0x12000000, 0x13000000
HOOKS = {
    0x45d746: 'allocate', 0x45d754: 'free', 0x458800: 'blankBitmap',
    0x458830: 'fileBitmap', 0x458860: 'destroyBitmap',
    0x45e47b: 'itoa', 0x45db32: 'sprintf',
}
RANGES = [(0x45af90, 0x45afc9), (0x45afd0, 0x45affb),
          (0x45b000, 0x45b0e9), (0x45b0f0, 0x45b2c1)]


class Oracle:
    def __init__(self):
        self.vm = Uc(UC_ARCH_X86, UC_MODE_32)
        self.vm.mem_map(0, 0x1000)
        self.vm.mem_map(BASE, (PE.OPTIONAL_HEADER.SizeOfImage + 4095) & ~4095)
        self.vm.mem_write(BASE, PE.get_memory_mapped_image())
        for address, size in [(CACHE, 0x10000), (STACK, 0x200000),
                              (HEAP, 0x400000), (STOP, 0x1000)]:
            self.vm.mem_map(address, size)
        self.alloc = HEAP
        self.serial = 0
        self.objects = {}
        self.context = 'init'
        self.operations = []
        self.steps = []
        self.instruction_count = 0
        self.external_call_count = 0
        self.vm.hook_add(UC_HOOK_CODE, self.hook)
        self.w32(DD + 0x14, 640)
        self.w32(DD + 0x18, 480)

    def u32(self, address):
        return struct.unpack('<I', self.vm.mem_read(address, 4))[0]

    def i32(self, address):
        return struct.unpack('<i', self.vm.mem_read(address, 4))[0]

    def w32(self, address, value):
        self.vm.mem_write(address, struct.pack('<I', value & 0xffffffff))

    def text(self, address):
        out = bytearray()
        for offset in range(512):
            value = self.vm.mem_read(address + offset, 1)[0]
            if not value:
                return out.decode('ascii')
            out.append(value)
        raise ValueError('Unterminated native string')

    def ret(self, value=0, pop=0):
        stack = self.vm.reg_read(UC_X86_REG_ESP)
        target = self.u32(stack)
        self.vm.reg_write(UC_X86_REG_EAX, value & 0xffffffff)
        self.vm.reg_write(UC_X86_REG_ESP, stack + 4 + pop)
        self.vm.reg_write(UC_X86_REG_EIP, target)

    def hook(self, vm, address, size, _):
        if address not in HOOKS:
            self.instruction_count += 1
            assert any(start <= address < end for start, end in RANGES), f'Unexpected x86 execution {address:08x}'
            return
        self.external_call_count += 1
        stack = vm.reg_read(UC_X86_REG_ESP)
        arg = lambda index: self.u32(stack + 4 + 4 * index)
        this = vm.reg_read(UC_X86_REG_ECX)
        kind = HOOKS[address]
        if kind == 'allocate':
            pointer = self.alloc
            self.alloc += (arg(0) + 255) & ~255
            assert self.alloc < HEAP + 0x400000
            self.ret(pointer)
        elif kind == 'free':
            self.ret()
        elif kind == 'itoa':
            value = arg(0)
            if value >= 0x80000000:
                value -= 0x100000000
            assert arg(2) == 10
            vm.mem_write(arg(1), str(value).encode() + b'\0')
            self.ret(arg(1))
        elif kind == 'sprintf':
            template = self.text(arg(1))
            assert template == '%s.m%s%s', template
            value = template % (self.text(arg(2)), self.text(arg(3)), self.text(arg(4)))
            vm.mem_write(arg(0), value.encode() + b'\0')
            self.ret(len(value))
        elif kind in ('blankBitmap', 'fileBitmap'):
            assert arg(0) == DD
            self.serial += 1
            if kind == 'fileBitmap':
                assert arg(2) == 2
                obj = {'serial': self.serial, 'filename': self.text(arg(1)),
                       'constructionContext': self.context, 'mode': 2}
                self.operations.append({'operation': 'construct', **obj})
            else:
                assert [arg(index) for index in (1, 2, 3)] == [640, 480, 2]
                obj = {'serial': self.serial, 'filename': None,
                       'constructionContext': self.context, 'mode': 2}
            self.objects[this] = obj
            self.ret(this, 12 if kind == 'fileBitmap' else 16)
        elif kind == 'destroyBitmap':
            assert this in self.objects, f'Unknown destroyed bitmap {this:08x}'
            obj = self.objects.pop(this)
            if obj['filename'] is not None:
                self.operations.append({'operation': 'destroy', **obj})
            self.ret()

    def call(self, address, args=()):
        stack = STACK + 0x1ff000
        self.w32(stack, STOP)
        for index, value in enumerate(args):
            self.w32(stack + 4 + index * 4, value)
        self.vm.reg_write(UC_X86_REG_ESP, stack)
        self.vm.reg_write(UC_X86_REG_ECX, CACHE)
        self.vm.reg_write(UC_X86_REG_EFLAGS, 2)
        self.vm.emu_start(address, STOP, count=250000)
        assert self.vm.reg_read(UC_X86_REG_EIP) == STOP, 'Instruction budget exhausted'

    def slots(self, after_request):
        result = []
        for index in range(9):
            slot = {'slot': index, 'column': self.i32(CACHE + 0x70 + index * 4),
                    'row': self.i32(CACHE + 0x94 + index * 4),
                    **self.objects[self.u32(CACHE + 4 + index * 4)]}
            # The constructor does not initialize this scratch array. Do not
            # turn arbitrary prior contents into an expected reset contract.
            if after_request:
                slot['protected'] = bool(self.u32(CACHE + 0xb8 + index * 4))
            result.append(slot)
        return result

    def reset(self, prefix='map/test', context='loading'):
        self.operations = []
        self.context = context
        if self.steps:
            self.call(0x45afd0)
        self.call(0x45af90)
        self.vm.mem_write(PREFIX, prefix.encode() + b'\0')
        self.call(0x45b000, [DD, PREFIX, 9, 9])
        self.steps.append({'kind': 'reset', 'context': context, 'prefix': prefix,
                           'operations': self.operations.copy(), 'slots': self.slots(False)})

    def request(self, label, cells, context):
        self.context = context
        self.operations = []
        for index, (column, row) in enumerate(cells):
            self.w32(REQUEST + index * 8, column)
            self.w32(REQUEST + index * 8 + 4, row)
        self.call(0x45b0f0, [REQUEST, len(cells)])
        result = {'kind': 'request', 'label': label, 'context': context,
                  'requested': [{'column': column, 'row': row} for column, row in cells],
                  'operations': self.operations.copy(), 'slots': self.slots(True)}
        self.steps.append(result)
        return result


def verified_maps():
    """Decode request inputs from original MMI profile structs, not cache code."""
    manifest = json.loads((ROOT / 'framework/data/manifest.json').read_text(encoding='utf8'))
    catalog = json.loads((ROOT / 'framework/data/catalog/maps.json').read_text(encoding='utf8'))
    result = []
    for item in catalog['maps']:
        resource = manifest['resources'][item['sourceResource']]
        obj = next(obj for obj in manifest['objects'] if obj['sha256'] == resource['sha256'])
        source = (source_path(obj['path'])).read_bytes()
        assert digest(source) == resource['sha256'], f'MMI hash mismatch: {item["id"]}'
        sections = {}
        fields = None
        for line in source.decode('latin1').splitlines():
            if line.startswith('[') and ']' in line:
                fields = sections[line[1:line.index(']')]] = {}
            elif fields is not None and '=' in line:
                key, value = line.split('=', 1)
                fields[key.strip()] = value.strip()

        def number(section, key):
            raw = bytes.fromhex(sections[section][key])
            assert len(raw) == 5 and sum(raw[:-1]) & 255 == raw[-1], f'Invalid MMI profile struct: {section}.{key}'
            return struct.unpack('<i', raw[:-1])[0]

        def cells(row, column):
            section = f'Chip_{row}_{column}'
            return [{'row': number(section, f'Map{index}Row'),
                     'column': number(section, f'Map{index}Column')} for index in range(1, 5)]

        start = {key: number('General', 'StartChip' + key.title()) for key in ('row', 'column')}
        assert start == item['start'], f'Catalog start mismatch: {item["id"]}'
        chips = []
        for chip in item['chips']:
            original = cells(chip['row'], chip['column'])
            assert original == chip['backgroundCells'], f'Catalog chip mismatch: {item["id"]}/{chip["row"]}/{chip["column"]}'
            chips.append({'row': chip['row'], 'column': chip['column'], 'backgroundCells': original})
        result.append({'id': item['id'], 'start': start, 'chips': chips,
                       'source': {'resourceId': item['sourceResource'], 'sha256': digest(source), 'bytes': len(source)}})
    return result


def request_cells(chip):
    # This is input preparation, not cache expectation computation. Original
    # 00417CB0 drops negative cells and keeps first occurrence field order.
    result = []
    for cell in chip['backgroundCells']:
        pair = (cell['column'], cell['row'])
        if min(pair) >= 0 and pair not in result:
            result.append(pair)
    return result


def call_evidence(address, target):
    raw = PE.get_data(address - BASE, 5)
    assert raw[0] == 0xe8 and address + 5 + struct.unpack('<i', raw[1:])[0] == target
    return {'address': f'{address:08X}', 'target': f'{target:08X}', 'bytes': raw.hex()}


def observe():
    oracle = Oracle()
    oracle.reset()
    oracle.request('initial-four', [(0, 0), (1, 0), (0, 1), (1, 1)], 'initial-empty-terrain-time01')
    oracle.request('same-four-new-palette-reversed', [(1, 1), (0, 1), (1, 0), (0, 0)], 'actor-plus-hud')
    oracle.request('new-before-protected-old', [(2, 2), (0, 0)], 'actor-plus-hud')
    oracle.request('unrequested-old-retained', [(0, 1)], 'changed-actor')
    oracle.request('duplicate-miss-then-hit', [(3, 3), (3, 3), (0, 1)], 'changed-actor')
    oracle.request('empty-request-retains-all', [], 'palette-only-change')
    oracle.request('hit-after-empty-request', [(3, 3)], 'palette-only-change')
    oracle.request('fill-all-nine', [(index, 4) for index in range(9)], 'all-nine')
    oracle.request('new-first-but-all-nine-protected', [(9, 9)] + [(index, 4) for index in range(9)], 'capacity-boundary')
    oracle.request('first-unprotected-wins', [(9, 8), (8, 4), (0, 4), (4, 4)], 'replace')
    oracle.request('later-retained-hit', [(7, 4), (9, 8)], 'later')
    oracle.reset('map/study', 'second-map-reset')
    oracle.request('reset-does-not-hit-old-map', [(0, 0), (1, 0), (0, 1), (1, 1)], 'fresh-initial')

    real = []
    for item in verified_maps():
        current = Oracle()
        current.reset('map/' + item['id'], 'initial-loading')
        start = next(chip for chip in item['chips'] if chip['row'] == item['start']['row'] and chip['column'] == item['start']['column'])
        current.request('declared-start', request_cells(start), 'initial-empty-terrain-time01')
        current.request('native-load-position', request_cells(item['chips'][0]), 'actor-terrain-time01')
        current.request('same-cell-after-hud', request_cells(item['chips'][0]), 'actor-portrait-hud')
        for index in sorted({len(item['chips']) // 4, len(item['chips']) // 2, len(item['chips']) - 1}):
            current.request('later-position-' + str(index), request_cells(item['chips'][index]), 'actor-portrait-hud')
        current.request('same-cell-after-transformation', request_cells(item['chips'][-1]), 'different-actor-portrait-hud')
        current.request('back-to-declared-start', request_cells(start), 'different-actor-portrait-hud')
        real.append({'mapId': item['id'], 'source': item['source'], 'start': item['start'],
                     'steps': current.steps, 'nativeInstructionCount': current.instruction_count,
                     'externalHookCalls': current.external_call_count})

    # Characterize selected native observations; these assertions do not
    # compute slot expectations for the generated fixture.
    assert not oracle.steps[2]['operations'], 'Hits must not reconstruct after palette change'
    assert oracle.steps[3]['slots'][0]['constructionContext'] == 'initial-empty-terrain-time01'
    assert oracle.steps[3]['slots'][1]['filename'] == 'map/test.m22'
    assert not oracle.steps[4]['operations'], 'Unrequested old slots survive'
    assert sum(event['operation'] == 'construct' for event in oracle.steps[5]['operations']) == 1
    assert not oracle.steps[6]['operations'] and not oracle.steps[7]['operations']
    assert not oracle.steps[9]['operations'], 'Protect all existing requested slots before processing an early miss'
    assert oracle.steps[10]['slots'][1]['filename'] == 'map/test.m89'
    assert not oracle.steps[11]['operations']

    calls = {
        'mapReset': (0x417d60, [0x40f514, 0x40f81e, 0x4149ef, 0x416190, 0x416a42, 0x419e7f]),
        'singlePositionRequest': (0x417cb0, [0x416405, 0x4165b8, 0x41689d, 0x416ae3, 0x417e7a]),
        'cacheRequest': (0x45b0f0, [0x40f652, 0x40fa28, 0x4155bb, 0x4156b8, 0x417d42]),
        'prepareWholeRouteAfterDice': (0x4150a0, [0x414e79]),
        'walkingStepAfterPrefetch': (0x414be0, [0x4159df, 0x415a57]),
    }
    return {
        'formatVersion': 1,
        'method': __doc__,
        'source': {'path': 'research/original/N2Game.exe', 'sha256': digest(BINARY)},
        'functions': [{'address': f'{start:08X}', 'endExclusive': f'{end:08X}',
                       'bytesSha256': digest(PE.get_data(start - BASE, end - start))} for start, end in RANGES],
        'hookedExternalFunctions': [{'address': f'{address:08X}', 'operation': kind} for address, kind in HOOKS.items()],
        'lifecycleCallSites': {name: [call_evidence(address, target) for address in addresses]
                               for name, (target, addresses) in calls.items()},
        'synthetic': {'steps': oracle.steps, 'nativeInstructionCount': oracle.instruction_count,
                      'externalHookCalls': oracle.external_call_count},
        'realMapCellSequences': real,
        'limits': [
            'GDI bitmap construction is hooked as serial and construction context; this fixture does not establish pixel/GDI correctness.',
            'Map request sequences are supplied characterization inputs decoded from original MMI; native movement planning is not executed.',
            'Synthetic ten-cell capacity request characterizes the cache function, not a naturally generated game request.',
            'Reset-step protected flags are unspecified scratch state and omitted; only request-step flags are defined.',
            'Lifecycle call sites are PE-verified static evidence; the oracle executes only the four cache functions.',
            'No original executable process, GUI, OS window, DirectDraw object, or display-mode change is started.',
        ],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true', help='Re-execute and compare with the checked-in fixture without writing it')
    args = parser.parse_args()
    observed = observe()
    text = json.dumps(observed, indent=2) + '\n'
    if args.check:
        expected = json.loads(OUTPUT.read_text(encoding='utf8'))
        if observed != expected:
            raise SystemExit('Original map cache fixture differs; regenerate and review the changes.')
    else:
        OUTPUT.write_text(text, encoding='utf8')
    cases = [observed['synthetic'], *observed['realMapCellSequences']]
    print(json.dumps({'check': args.check, 'output': str(OUTPUT),
                      'syntheticSteps': len(cases[0]['steps']), 'realMaps': len(cases) - 1,
                      'realSteps': sum(len(case['steps']) for case in cases[1:]),
                      'nativeInstructions': sum(case['nativeInstructionCount'] for case in cases),
                      'externalHookCalls': sum(case['externalHookCalls'] for case in cases),
                      'fixtureBytes': len(text.encode()), 'allCharacterizationAssertions': True}))


if __name__ == '__main__':
    main()
