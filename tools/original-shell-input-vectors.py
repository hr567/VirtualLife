"""Execute native mouse release/rectangle helpers for the original shell.

The rectangle arguments are the immediate values at 00403903/00403940,
00404038/0040408e and 00422b67/00422ba3. No graphics or OS calls are reached;
the native input object contains one left-button release, with no prior press.
"""
import argparse
import hashlib
import json
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'research/tools/python-packages'))
import pefile
from unicorn import Uc, UC_ARCH_X86, UC_MODE_32
from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_ECX, UC_X86_REG_ESP

SOURCE = ROOT / 'research/original/N2Game.exe'
SOURCE_HASH = 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0'
assert hashlib.sha256(SOURCE.read_bytes()).hexdigest() == SOURCE_HASH
PE = pefile.PE(str(SOURCE))
VM = Uc(UC_ARCH_X86, UC_MODE_32)
VM.mem_map(0x400000, (PE.OPTIONAL_HEADER.SizeOfImage + 4095) & ~4095)
VM.mem_write(0x400000, PE.get_memory_mapped_image())
VM.mem_map(0x10000000, 0x100000)
VM.mem_map(0x20000000, 0x1000)
VM.mem_map(0x30000000, 0x1000)


def put(address, value):
    VM.mem_write(address, struct.pack('<I', value & 0xffffffff))


def accepted(kind, point, rect):
    this, stack, stop = 0x20000000, 0x10080000, 0x30000000
    VM.mem_write(this, bytes(0x400))
    put(this + 0xc, point[0])
    put(this + 0x10, point[1])
    put(this + 0x120, 1)
    put(this + 0x128, 0xc)  # DIMOFS_BUTTON0
    put(this + 0x12c, 0)    # release, no preceding press required
    put(this + 0x328, 1 if kind == 'doubleClick' else 0)
    put(stack, stop)
    for index, value in enumerate(rect):
        put(stack + 4 + index * 4, value)
    VM.reg_write(UC_X86_REG_ECX, this)
    VM.reg_write(UC_X86_REG_ESP, stack)
    VM.emu_start(0x459b00 if kind == 'doubleClick' else 0x459a20, stop, count=1000)
    return bool(VM.reg_read(UC_X86_REG_EAX) & 255)


vectors = []


def observe(screen, control, kind, rect, extra=()):
    left, top, right, bottom = rect
    points = [(left, top), (right, bottom), (left - 1, top), (right + 1, top),
              (left, top - 1), (right, bottom + 1), (left + 1, top + 1), *extra]
    for point in dict.fromkeys(points):
        vectors.append({'screen': screen, 'control': control, 'kind': kind,
                        'point': list(point), 'accepted': accepted(kind, point, rect)})


observe('menu', 'menu-0', 'release', (237, 143, 392, 168), [(300, 150)])
for screen in ['mainLoad', 'save', 'load']:
    main = screen == 'mainLoad'
    left, select_right, double_right = (134, 407, 477) if main else (144, 337, 446)
    for slot in [0, 7]:
        top = (117 if main else 71) + slot * 36
        select_bottom = top + (21 if main else 25)
        double_bottom = top + 21
        far_right = (select_right + 20, top + 8)
        for kind, rect in [('release', (left, top, select_right, select_bottom)),
                           ('doubleClick', (left, top, double_right, double_bottom))]:
            observe(screen, f'save-slot-{slot}', kind, rect,
                    [far_right, (left + 20, top + 22), (left + 20, top + 25)])

result = {'sourceSha256': SOURCE_HASH,
          'functions': ['0x00459a20', '0x00459b00', '0x0045aae0'],
          'callSites': ['0x00403903', '0x00403940', '0x00404038', '0x0040408e',
                        '0x00422b67', '0x00422ba3'],
          'input': 'one DIMOFS_BUTTON0 release; no prior press; double-click flag set only for doubleClick vectors',
          'vectors': vectors}
target = ROOT / 'tests/fixtures/original-shell-input.json'
parser = argparse.ArgumentParser()
parser.add_argument('--check', action='store_true')
args = parser.parse_args()
data = json.dumps(result, ensure_ascii=False, indent=2) + '\n'
if args.check:
    assert target.read_text(encoding='utf-8') == data, 'Original shell input vectors differ'
else:
    target.write_text(data, encoding='utf-8')
print(json.dumps({'vectors': len(vectors), 'check': args.check}))
