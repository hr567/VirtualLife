"""Capture new original x86 background-three initialization and draw evidence.

Seed 3 and both sexes reuse sequence 0's input shape, but are fresh native
executions, not claims about the old sequence. The original GUI is never run.
Only existing graphics/audio/input boundaries and inert BMP identities are used.
--check repeats initialization, one actual Intro loop and three combat loops.
"""

import argparse
import copy
import hashlib
import importlib.util
import json
import struct
import sys
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[3]
import sys
sys.path.insert(0, str(ROOT / 'tools/resources'))
from source_paths import source_path
OUTPUT = ROOT / 'tests/fixtures/original-battle-background-three.json'
BASELINE = ROOT / 'tests/fixtures/original-battle.json'
SOURCE_SHA256 = 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0'
SPEC = importlib.util.spec_from_file_location('original_battle_vectors', ROOT / 'tests/tools/original/original-battle-vectors.py')
original = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(original)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def code(address, length):
    return original.PE.get_data(address - original.PE.OPTIONAL_HEADER.ImageBase, length)


def resources_from_pe(manifest):
    def name(address):
        path = original.PE.get_string_at_rva(address - original.PE.OPTIONAL_HEADER.ImageBase)
        path = path.decode('gbk').replace('\\', '/').lower().lstrip('./')
        return next(candidate for candidate in [path, 'install/' + path, 'cd/data/' + path, 'cd/' + path]
                    if candidate in manifest['resources'])

    def pointer(address):
        return name(struct.unpack('<I', code(address, 4))[0])

    return {'background': pointer(0x4801f8 + 3 * 4),
            'foreground': pointer(0x48021c + 3 * 4),
            'panels': [{'resource': name(0x4800c0 + index * 40),
                        'x': struct.unpack('<i', code(0x4800b8 + index * 40, 4))[0],
                        'y': struct.unpack('<i', code(0x4800bc + index * 40, 4))[0]}
                       for index in range(8)]}


class PanelMachine(original.BattleMachine):
    def __init__(self, resources, seed, inp, persistent):
        self.resources = resources
        self.bitmap_objects = {}
        self.observed = []
        self.frame_draws = []
        self.intro = False
        super().__init__(seed, inp, persistent, 100, 'none', 3)
        self.initial = self.snap()
        for index, (address, identity) in enumerate([
            (0x4ba578, {'category': 'background', 'resource': resources['background']}),
            (0x4ba57c, {'category': 'foreground', 'resource': resources['foreground']}),
            *[(0x4ba558 + panel * 4, {'category': 'panel', 'panel': panel, 'resource': meta['resource']})
              for panel, meta in enumerate(resources['panels'])],
        ]):
            obj = 0x200c0000 + index * 32
            original.put(self.vm, address, obj)
            original.put(self.vm, obj, 0x20000000)
            self.bitmap_objects[obj] = identity

    def hook(self, vm, address, size, data):
        if not self.active:
            return super().hook(vm, address, size, data)
        if address == 0x433c02:
            self.observed = []
        elif address == 0x30000010:
            identity = self.bitmap_objects.get(vm.reg_read(original.UC_X86_REG_ECX))
            if identity:
                sp = vm.reg_read(original.UC_X86_REG_ESP)
                self.observed.append({**identity, 'order': len(self.observed),
                                      'x': original.get(vm, sp + 4), 'y': original.get(vm, sp + 8),
                                      'returnSite': f'{original.get(vm, sp, signed=False):08X}'})
        elif address in [0x458550, 0x458570]:
            obj = vm.reg_read(original.UC_X86_REG_ECX)
            for name, (pointer, track) in self.tracks.items():
                if obj == pointer:
                    self.observed.append({'category': 'animation', 'name': name, 'resource': track['resource'],
                                          'frame': original.get(vm, obj + 0x1c),
                                          'x': original.get(vm, obj + 0xc), 'y': original.get(vm, obj + 0x10),
                                          'order': len(self.observed)})
                    break
        elif address == 0x459b60 and self.intro:
            # A normal Enter edge exits the actual native Intro after its draw.
            assert original.get(vm, vm.reg_read(original.UC_X86_REG_ESP) + 4) == 0x1c
            self.ret(4, 1)
            return
        super().hook(vm, address, size, data)
        if address in [0x4345c8, 0x4345f3]:
            self.frame_draws.append(copy.deepcopy(self.observed))

    def intro_draws(self):
        self.intro = True
        stack = self.vm.reg_read(original.UC_X86_REG_ESP)
        self.call(0x432f10)
        assert self.snap() == self.initial, 'Intro draw/input must not change initialization or RNG'
        self.vm.reg_write(original.UC_X86_REG_ESP, stack)
        self.intro = False
        return copy.deepcopy(self.observed)


def export():
    assert digest(original.SOURCE.read_bytes()) == SOURCE_SHA256
    baseline_bytes = BASELINE.read_bytes()
    baseline = json.loads(baseline_bytes)
    assert baseline['sourceSha256'] == SOURCE_SHA256
    sequence = baseline['sequences'][0]
    assert sequence['input']['stage'] == 2 and sequence['persistent']['visits'] == 1
    manifest = json.loads((ROOT / 'framework/data/manifest.json').read_bytes())
    resources = resources_from_pe(manifest)
    assert resources['background'] == 'install/pm0e/pm0e01d.bmp'
    assert resources['panels'][5] == {'resource': 'install/pm0e/pm0e11.bmp', 'x': 0, 'y': 356}
    instructions = []
    for address, expected in [(0x433012, 'ff5004'), (0x433015, 'e8a6daffff'),
                              (0x433039, 'ff5008'), (0x433042, '8b0d6ca54b00'),
                              (0x43304e, '68640100006a00ff5008')]:
        assert code(address, len(expected) // 2) == bytes.fromhex(expected)
        instructions.append({'address': f'{address:08X}', 'bytes': expected})
    objects = {obj['sha256']: obj for obj in manifest['objects']}
    sources = {}
    for resource in [resources['background'], resources['foreground'], *[panel['resource'] for panel in resources['panels']]]:
        sha = manifest['resources'][resource]['sha256']
        raw = (source_path(objects[sha]['path'])).read_bytes()
        assert digest(raw) == sha
        sources[resource] = {'sourceSha256': sha, 'width': struct.unpack_from('<i', raw, 18)[0],
                             'height': struct.unpack_from('<i', raw, 22)[0]}
    cases = {}
    for sex, name in [(0, 'maleIntro'), (1, 'femaleIntro')]:
        inp = copy.deepcopy(sequence['input'])
        inp['sex'] = sex
        persistent = copy.deepcopy(sequence['persistent'])
        intro = PanelMachine(resources, 3, inp, persistent)
        initial = intro.initial
        assert [initial[key] for key in ['background', 'playerClass', 'enemy', 'rngState', 'rngDraws']] == [3, 27, 0, 3173050, 1]
        intro_draws = intro.intro_draws()
        assert [draw['category'] for draw in intro_draws] == ['background', 'animation', 'animation', 'foreground', 'panel']
        panel = intro_draws[-1]
        assert [panel[key] for key in ['panel', 'resource', 'x', 'y', 'returnSite']] == [5, 'install/pm0e/pm0e11.bmp', 0, 356, '00433058']
        machine = PanelMachine(resources, 3, inp, persistent)
        assert machine.initial == initial
        assert machine.intro_draws() == intro_draws
        frames = machine.run()['frames']
        assert len(frames) == len(machine.frame_draws) == 3
        for index, frame in enumerate(frames):
            assert frame['after']['background'] == 3
            frame['index'] = index
            frame['draws'] = machine.frame_draws[index]
        cases[name] = {'seed': 3, 'input': inp, 'persistent': persistent, 'step': 100, 'mode': 'none',
                       'context': f'3:{sex}:27:0', 'initial': initial, 'introDraws': intro_draws, 'frames': frames}
    return {'formatVersion': 1, 'sourceSha256': SOURCE_SHA256,
            'inputTemplate': {'path': BASELINE.relative_to(ROOT).as_posix(), 'sha256': digest(baseline_bytes),
                              'sequence': 0, 'overrides': ['seed=3', 'input.sex=0 or 1'],
                              'newNativeExecution': True},
            'resources': resources, 'sources': sources, 'cases': cases,
            'sourceEvidence': {'introInstructions': instructions,
                               'panelTable': '004800B8', 'panelStride': 40, 'panelObjectTable': '004BA558',
                               'introPanelObject': '004BA56C', 'introCall': '00432F10'},
            'method': 'Execute original 004330F0/00431540 initialization for fresh seed 3 inputs, then original 00432F10 Intro with a normal Enter edge after its actual draw. A separate identical machine repeats that Intro and then executes three complete 00433BF4 combat loops. Native RNG and numeric selection run unchanged; inert bitmap identities record original indirect draw calls. PE table strings/coordinates are resolved separately from the runtime rendering catalog.',
            'limits': ['Two fresh stage-2, no-career, visits-1 cases and three combat frames each; not an existing original-battle sequence replay or a full gameplay run.',
                       'Graphics calls are observed with inert objects; pixel colors require the separate original-battle-retained-gdi fixture.']}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    result = export()
    encoded = (json.dumps(result, ensure_ascii=False, separators=(',', ':')) + '\n').encode('utf8')
    if args.check:
        assert OUTPUT.read_bytes() == encoded, 'Background-three original execution changed; review independently'
    else:
        OUTPUT.write_bytes(encoded)
    print(json.dumps({'verified': True, 'cases': len(result['cases']), 'combatFrames': 6,
                      'fixtureSha256': digest(encoded), 'check': args.check}), flush=True)
