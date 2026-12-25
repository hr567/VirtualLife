"""Record original FLIC pixels that must cover the god-word bitmaps.

Replays the original 00458030 decoder in an isolated VM; no original GUI and
no product decoder are used. Draw order comes from the independent combat-call
trace, and display colors come from the original construction/effect palette
observation. --check repeats native decoding and compares the complete fixture.
"""

import argparse
import hashlib
import importlib.util
import io
import json
import struct
import sys
from pathlib import Path


sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[3]
import sys
sys.path.insert(0, str(ROOT / 'tools/resources'))
from source_paths import source_path
OUTPUT = ROOT / 'tests/fixtures/original-battle-god-overlap.json'
DRAW_FIXTURE = ROOT / 'tests/fixtures/original-battle-card-draws.json'
PALETTE_FIXTURE = ROOT / 'tests/fixtures/original-battle-portraits-gdi.json'
SPEC = importlib.util.spec_from_file_location('original_battle_vectors', ROOT / 'tests/tools/original/original-battle-vectors.py')
original = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(original)
from PIL import Image
SOURCE_SHA256 = 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0'


def digest(data):
    return hashlib.sha256(data).hexdigest()


def code(address, length):
    return original.PE.get_data(address - original.PE.OPTIONAL_HEADER.ImageBase, length)


def native_load(vm, data, source_address, stack):
    """Execute the original loader with byte-file and allocation boundaries only."""
    cursor = 0
    events = []
    handle = 3

    def hook(machine, address, size, user_data):
        nonlocal cursor
        sp = machine.reg_read(original.UC_X86_REG_ESP)
        ret, first, second, third = struct.unpack('<4I', machine.mem_read(sp, 16))
        if address == 0x45ed71:  # _open(filename, binary)
            assert second == 0x8000
            value = handle
        elif address == 0x45eb7b:  # _read(handle, destination, count)
            assert first == handle and cursor + third <= len(data)
            events.append({'operation': 'read', 'offset': cursor, 'length': third})
            machine.mem_write(second, data[cursor:cursor + third])
            cursor += third
            value = third
        elif address == 0x45ea2e:  # _lseek(handle, absolute offset, SEEK_SET)
            assert first == handle and third == 0
            cursor = second
            events.append({'operation': 'seek', 'offset': cursor, 'whence': third})
            value = cursor
        elif address == 0x45df0e:  # malloc(file length)
            assert first == len(data)
            value = source_address
        elif address == 0x45ea1d:  # _tell(handle)
            assert first == handle
            value = cursor
        elif address == 0x467cde:  # _filelength(handle)
            assert first == handle
            value = len(data)
        elif address == 0x45eac8:  # _close(handle)
            assert first == handle
            value = 0
        else:
            raise AssertionError(hex(address))
        machine.reg_write(original.UC_X86_REG_EAX, value)
        machine.reg_write(original.UC_X86_REG_ESP, sp + 4)
        machine.reg_write(original.UC_X86_REG_EIP, ret)

    hooks = [vm.hook_add(original.UC_HOOK_CODE, hook, begin=address, end=address)
             for address in [0x45ed71, 0x45eb7b, 0x45ea2e, 0x45df0e, 0x45ea1d, 0x467cde, 0x45eac8]]
    sp = stack + 0x1fff00
    filename = source_address + 0x1ff000
    vm.mem_write(filename, b'dx2.flc\0')
    vm.mem_write(sp, struct.pack('<3I', 0x1000, filename, 0))
    vm.reg_write(original.UC_X86_REG_ESP, sp)
    vm.emu_start(0x457a80, 0x1000, count=10000)
    assert vm.reg_read(original.UC_X86_REG_EIP) == 0x1000
    assert vm.reg_read(original.UC_X86_REG_EAX) == source_address
    for hook_id in hooks:
        vm.hook_del(hook_id)
    first_frame = struct.unpack_from('<I', data, 0x50)[0]
    assert events == [{'operation': 'read', 'offset': 0, 'length': 128},
                      {'operation': 'seek', 'offset': first_frame, 'whence': 0},
                      {'operation': 'read', 'offset': first_frame, 'length': len(data) - first_frame}]
    assert bytes(vm.mem_read(source_address + 16, len(data) - first_frame)) == data[first_frame:]
    return events


def pillow_frames(data):
    """Preserve palette/pixel chunks; remove only unsupported non-pixel metadata."""
    frame_count = struct.unpack_from('<H', data, 6)[0]
    cursor = struct.unpack_from('<I', data, 0x50)[0]
    frames = []
    for _ in range(frame_count):
        size, magic, count = struct.unpack_from('<IHH', data, cursor)
        assert magic == 0xf1fa and cursor + size <= len(data)
        chunk_at = cursor + 16
        chunks = []
        for _ in range(count):
            length, kind = struct.unpack_from('<IH', data, chunk_at)
            assert kind in [4, 7, 15, 18] and length >= 6 and chunk_at + length <= cursor + size
            if kind != 18:  # Postage stamp does not change the displayed index plane.
                chunks.append(data[chunk_at:chunk_at + length])
            chunk_at += length
        assert chunk_at == cursor + size
        header = bytearray(data[cursor:cursor + 16])
        struct.pack_into('<IHH', header, 0, 16 + sum(map(len, chunks)), magic, len(chunks))
        frames.append(bytes(header) + b''.join(chunks))
        cursor += size
    header = bytearray(data[:128])
    struct.pack_into('<I', header, 0, 128 + sum(map(len, frames)))
    struct.pack_into('<II', header, 0x50, 128, 128 + len(frames[0]))
    normalized = bytes(header) + b''.join(frames)
    observed = []
    with Image.open(io.BytesIO(normalized)) as image:
        for frame in range(2):
            image.seek(frame)
            assert image.mode == 'P' and image.size == (640, 480)
            observed.append(digest(image.tobytes()))
    return {'decoder': 'Pillow FLI plugin', 'normalizedSha256': digest(normalized),
            'normalization': 'Remove the non-frame F100 file prefix and type-18 postage stamp; preserve every palette, BRUN and SS2 chunk byte.',
            'frames': [{'frame': frame, 'indicesSha256': sha} for frame, sha in enumerate(observed)]}


def export():
    assert digest(original.SOURCE.read_bytes()) == SOURCE_SHA256
    calls = []
    for address, target in [(0x430050, 0x4582d0), (0x43006a, 0x458760), (0x458768, 0x458b20)]:
        instruction = code(address, 5)
        assert instruction[0] == 0xe8
        assert address + 5 + struct.unpack('<i', instruction[1:])[0] == target
        calls.append({'address': f'{address:08X}', 'target': f'{target:08X}', 'bytes': instruction.hex()})
    assert code(0x430059, 2) == bytes.fromhex('6a01')
    manifest = json.loads((ROOT / 'framework/data/manifest.json').read_bytes())
    objects = {item['sha256']: item for item in manifest['objects']}

    def source(resource):
        expected = manifest['resources'][resource]['sha256']
        data = (source_path(objects[expected]['path'])).read_bytes()
        assert digest(data) == expected, resource
        return data

    draw_bytes = DRAW_FIXTURE.read_bytes()
    draw_fixture = json.loads(draw_bytes)
    assert draw_fixture['sourceSha256'] == SOURCE_SHA256
    case = next(case for case in draw_fixture['cases'] if case['sequence'] == 9)
    resource = 'install/pm0e/dx2.flc'
    for index in [92, 93]:
        frame = case['frames'][index]
        effect = next(draw for draw in frame['animationDraws'] if draw['name'] == 'god1')
        assert [effect['resource'], effect['frame'], effect['x'], effect['y']] == [resource, 1, 0, 0]
        words = [draw for draw in frame['draws'] if draw['category'] == 'god']
        assert len(words) == 8
        assert all(word['order'] < effect['order'] for word in words)
    words = [draw for draw in case['frames'][92]['draws'] if draw['category'] == 'god']
    baseline = json.loads((ROOT / 'tests/fixtures/original-battle.json').read_bytes())
    initial = dict(zip(baseline['frameFields'], baseline['sequences'][9]['frames'][0]['after'], strict=True))
    context = f"{initial['background']}:{case['input']['sex']}:{initial['playerClass']}:{initial['enemy']}"
    assert context == '8:0:7:2'
    palette_bytes = PALETTE_FIXTURE.read_bytes()
    palette_fixture = json.loads(palette_bytes)
    palette = palette_fixture['palettes'][palette_fixture['contexts'][context]['palette']]
    effect_palette = palette_fixture['effectPalettes'][resource]
    assert [effect_palette['first'], effect_palette['last']] == [62, 101]
    colors = palette['rgba'][:]
    colors[62 * 4:102 * 4] = effect_palette['rgba']
    assert colors[:4] == [0, 0, 0, 255] and colors[255 * 4:] == [255, 255, 255, 255]

    glyphs = []
    glyph_sources = {}
    for word in words:
        data = source(word['resource'])
        assert data[:2] == b'BM'
        width, height = struct.unpack_from('<ii', data, 18)
        assert (width, height) == (48, 48)
        assert struct.unpack_from('<H', data, 28)[0] == 8
        assert struct.unpack_from('<I', data, 30)[0] == 0
        offset = struct.unpack_from('<I', data, 10)[0]
        pitch = (width + 3) & ~3
        indices = b''.join(data[offset + (height - 1 - row) * pitch:
                               offset + (height - 1 - row) * pitch + width] for row in range(height))
        assert indices[0] == 254 and set(indices) <= {0, 254, 255}
        color_table = 14 + struct.unpack_from('<I', data, 14)[0]
        assert data[color_table:color_table + 3] == bytes([0, 0, 0])
        assert data[color_table + 255 * 4:color_table + 255 * 4 + 3] == bytes([255, 255, 255])
        glyphs.append((word, width, height, indices))
        glyph_sources[word['resource']] = {'sourceSha256': digest(data), 'width': width, 'height': height}

    data = source(resource)
    assert digest(data) == effect_palette['sourceSha256']
    frames, width, height = struct.unpack_from('<HHH', data, 6)
    assert (frames, width, height) == (12, 640, 480)
    assert struct.unpack_from('<H', data, 4)[0] == 0xaf12
    first_frame = struct.unpack_from('<I', data, 0x50)[0]
    assert first_frame == 0xb5a
    assert struct.unpack_from('<IH', data, 128) == (first_frame - 128, 0xf100)
    assert struct.unpack_from('<H', data, first_frame + 4)[0] == 0xf1fa
    loader_instructions = []
    for address, expected in [
        (0x457ab7, '8d4c241068800000005157e8b4700000'),
        (0x457af2, '8b5424606a005257e82f6f0000'),
        (0x457bde, 'c7460a10000000'),
        (0x457bfb, '8d4e10505157e8756f0000'),
    ]:
        assert code(address, len(expected) // 2) == bytes.fromhex(expected)
        loader_instructions.append({'address': f'{address:08X}', 'bytes': expected})
    vm = original.Uc(original.UC_ARCH_X86, original.UC_MODE_32)
    base = original.PE.OPTIONAL_HEADER.ImageBase
    vm.mem_map(base, (original.PE.OPTIONAL_HEADER.SizeOfImage + 4095) & ~4095)
    vm.mem_write(base, original.PE.get_memory_mapped_image())
    source_address, destination, stack = 0x10000000, 0x11000000, 0x12000000
    for address in [source_address, destination, stack]:
        vm.mem_map(address, 0x200000)
    # Original loader reads the AF12 header's first-frame offset at +0x50,
    # seeks past F100, and constructs the decoder's retained 16-byte header.
    loader_events = native_load(vm, data, source_address, stack)
    native_hashes = []
    for _ in range(2):
        sp = stack + 0x1fff00
        vm.reg_write(original.UC_X86_REG_ESP, sp)
        vm.mem_write(sp, struct.pack('<5I', 0x1000, source_address, destination, width, height))
        vm.emu_start(0x458030, 0x1000, count=3000000)
        assert vm.reg_read(original.UC_X86_REG_EIP) == 0x1000
        native_hashes.append(digest(bytes(vm.mem_read(destination, width * height))))
    effect_indices = bytes(vm.mem_read(destination, width * height))
    assert digest(effect_indices) == '9f30e2c0c6d7b37494dd5f4d6956002e143dcc651282400968872550d3df58b2'
    independent = pillow_frames(data)
    assert native_hashes == [frame['indicesSha256'] for frame in independent['frames']]
    opaque_overlap = 0
    pixels = []
    for word, glyph_width, glyph_height, indices in glyphs:
        for index, glyph_source in enumerate(indices):
            if glyph_source == 254:
                continue
            x = word['x'] + index % glyph_width
            y = word['y'] + index // glyph_width
            effect_source = effect_indices[y * width + x]
            if effect_source == 1:
                continue
            opaque_overlap += 1
            expected = colors[effect_source * 4:effect_source * 4 + 4]
            reversed_color = colors[glyph_source * 4:glyph_source * 4 + 4]
            if expected != reversed_color:
                pixels.append({'x': x, 'y': y, 'word': word['kind'],
                               'glyphSource': glyph_source, 'effectSource': effect_source,
                               'expectedRgba': expected, 'reversedRgba': reversed_color})
    assert (opaque_overlap, len(pixels)) == (1095, 1092)
    sample = next(pixel for pixel in pixels if (pixel['x'], pixel['y']) == (341, 142))
    assert sample == {'x': 341, 'y': 142, 'word': 10, 'glyphSource': 0, 'effectSource': 84,
                      'expectedRgba': [76, 72, 72, 255], 'reversedRgba': [0, 0, 0, 255]}
    return {
        'formatVersion': 1, 'sourceSha256': SOURCE_SHA256,
        'sequence': 9, 'context': context, 'resource': resource, 'effectSourceSha256': digest(data),
        'frame': 1, 'originalFrames': [92, 93], 'transparentIndex': 1,
        'nativeDecoder': '00458030', 'decodedFrames': [0, 1],
        'nativeLoader': {'address': '00457A80', 'mode': 0, 'firstFrameOffset': first_frame,
                         'prefix': {'offset': 128, 'length': first_frame - 128, 'type': 'F100'},
                         'instructions': loader_instructions, 'fileEvents': loader_events},
        'independentCrosscheck': independent,
        'nativeIndicesSha256': digest(effect_indices),
        'drawFixture': {'path': DRAW_FIXTURE.relative_to(ROOT).as_posix(), 'sha256': digest(draw_bytes)},
        'palette': {'rgba': colors, 'sha256': digest(bytes(colors)),
                    'constructionSha256': palette['sha256'],
                    'sourceFixture': PALETTE_FIXTURE.relative_to(ROOT).as_posix(),
                    'sourceFixtureSha256': digest(palette_bytes), 'effectBand': [62, 101]},
        'glyphSources': glyph_sources,
        'overlap': {'opaque': opaque_overlap, 'visibleDifferences': len(pixels)},
        'pixels': pixels,
        'sourceEvidence': {'calls': calls, 'keyOnePush': {'address': '00430059', 'bytes': '6a01'},
                           'wordDrawsPrecedeGodFlic': True},
        'method': 'Original isolated x86 loader 00457A80 seeks to AF12 header offset +0x50, skips the F100 prefix, and constructs its in-memory FLIC stream using only stubbed byte-file and allocation boundaries. Original decoder 00458030 produces frames 0 and 1; their index-plane hashes independently match Pillow. Independent original combat-call trace shows all eight god-word blits before god1 FLIC at sequence 9 frames 92/93 (actual media frame 1). Numeric FLIC key 1 is confirmed by original constructor instructions. Original BMP words use only black 0, first-pixel transparency 254 and white 255; black and white display colors are unchanged by construction. Record every overlapping non-key pixel whose original FLIC-on-top RGB differs from reversed word-on-top RGB.',
        'limits': ['One concrete frame of dx2.flc and its eight visible word resources; not a claim about every god-effect frame.'],
    }


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    result = export()
    encoded = (json.dumps(result, ensure_ascii=False, separators=(',', ':')) + '\n').encode('utf8')
    if args.check:
        assert OUTPUT.read_bytes() == encoded, 'Original god-overlap fixture differs; review native decoder evidence'
    else:
        OUTPUT.write_bytes(encoded)
    print(json.dumps({'verified': True, 'pixels': len(result['pixels']),
                      'fixtureSha256': digest(encoded), 'check': args.check}), flush=True)
