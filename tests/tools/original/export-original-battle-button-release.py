"""Capture original release feedback before ordinary-battle attack guards.

Controlled guard states reuse the independently frozen original button cases.
The real button constructor, input-query branches, crop update and bitmap draw
run in Unicorn. No original GUI or OS pointer-event replay is performed.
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
OUTPUT = ROOT / 'tests/fixtures/original-battle-button-release.json'
BASELINE = ROOT / 'tests/fixtures/original-battle-button.json'
HUD_TOOL = ROOT / 'tests/tools/original/export-original-battle-hud-draws.py'
HUD_TOOL_SHA = '8c3191e2e8280b52b96e0fe92442fcfc076c60432723959b04b1646aed476570'
SPEC = importlib.util.spec_from_file_location('original_battle_hud_draws', HUD_TOOL)
hud = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(hud)
native = hud.original


def digest(data):
    return hashlib.sha256(data).hexdigest()


class ReleaseMachine(hud.HudMachine):
    def __init__(self, selection, resources, state):
        self.guard_running = False
        self.hover_result = False
        self.guard_accepted = None
        super().__init__(selection, resources, [], 42, native.before(), native.persistent(), 100, 'none', 1)
        fields = {'playerCooldown': (0x4ba77c, 2), 'playerTenths': (0x4ba3e4, 2),
            'playerSeconds': (0x4ba448, 2), 'playerAttacking': (0x4ba778, 4),
            'enemyAttacking': (0x4ba750, 4), 'dealing': (0x4ba59c, 4),
            'won': (0x4ba64c, 4), 'lost': (0x4ba6c4, 4)}
        for field, (address, width) in fields.items():
            native.put(self.vm, address, state[field], width)
        native.put(self.vm, 0x4ba7c8, any(state['selected']))
        for index, selected in enumerate(state['selected']):
            native.put(self.vm, 0x4ba668 + index, selected, 1)
        self.state = state
        for address in [0x433f52, 0x434186]:
            self.vm.hook_add(native.UC_HOOK_CODE, self.hook, begin=address, end=address)

    def hook(self, vm, address, size, data):
        if self.guard_running and address in [0x433f52, 0x434186]:
            self.guard_accepted = address == 0x433f52
            vm.reg_write(native.UC_X86_REG_EIP, native.STOP)
            return
        if self.active and not self.graphics_initializing and address == 0x4599b0:
            sp = vm.reg_read(native.UC_X86_REG_ESP)
            if native.get(vm, sp, signed=False) == 0x45a211:
                self.input_queries.append({'function': '004599B0', 'returnSite': '0045A211',
                    'rect': [native.get(vm, sp + offset) for offset in [4, 8, 12, 16]],
                    'returned': int(self.hover_result), 'meaning': 'pointer within button rectangle'})
                self.ret(16, int(self.hover_result))
                return
        super().hook(vm, address, size, data)

    def observe_update(self, release, hover, guard=True):
        self.guard_running = guard
        self.guard_accepted = None
        self.hover_result = hover
        self.attack = release
        self.record = True
        self.draw_order = 0
        self.draws_observed = []
        self.input_queries = []
        self.button_invocations = []
        before = bytes(self.vm.mem_read(0x200f1000, 52))
        rules_before = self.snap(native.FRAME_FIELDS)
        self.vm.reg_write(native.UC_X86_REG_EBX, 0)
        self.vm.reg_write(native.UC_X86_REG_ESI, int(self.state['resultStarted']))
        if guard:
            self.call(0x433e9b)
            assert self.guard_accepted is not None
        else:
            self.vm.reg_write(native.UC_X86_REG_ECX, 0x200f1000)
            self.call(0x45a090, [native.get(self.vm, 0x4b640c, signed=False)])
        after = bytes(self.vm.mem_read(0x200f1000, 52))
        rules_after = self.snap(native.FRAME_FIELDS)
        assert rules_before == rules_after, 'Guard probe must stop before attack commitment or alter no rule state'
        draws = [draw for draw in self.draws_observed if draw['category'] == 'button']
        assert len(draws) <= 1
        return {'releaseQuery': release, 'hoverQuery': hover, 'heldQuery': False,
            'entry': '00433E9B' if guard else '0045A090',
            'endpoint': ('00433F52' if self.guard_accepted else '00434186') if guard else 'return',
            'attackAccepted': self.guard_accepted, 'ruleStateUnchanged': True,
            'beforeBytes': before.hex(), 'afterBytes': after.hex(),
            'beforeWords': list(struct.unpack('<13I', before)),
            'afterWords': list(struct.unpack('<13I', after)),
            'inputQueries': copy.deepcopy(self.input_queries), 'draws': copy.deepcopy(draws)}


def export():
    assert digest(HUD_TOOL.read_bytes()) == HUD_TOOL_SHA
    assert digest(native.SOURCE.read_bytes()) == hud.SOURCE_SHA256
    baseline_bytes = BASELINE.read_bytes()
    baseline = json.loads(baseline_bytes)
    assert baseline['sourceSha256'] == hud.SOURCE_SHA256
    selection, resources = hud.resources_from_pe()
    cases = []
    for case in baseline['cases']:
        machine = ReleaseMachine(selection, resources, case['state'])
        released = machine.observe_update(True, False)
        assert released['attackAccepted'] == case['attackAccepted'], case['name']
        assert bool(released['draws']) == case['buttonVisible'], case['name']
        followup = None
        if case['buttonVisible']:
            draw, = released['draws']
            assert draw['resource'] == selection['button'] and [draw['x'], draw['y']] == [465, 373]
            assert draw['crop'] == [0, 98, 49, 147] and draw['frame'] == 2
            assert draw['returnSite'] == '0045A1ED'
            assert len(released['inputQueries']) == 1 and released['inputQueries'][0]['returned'] == 1
            assert released['afterWords'][7] == 1
            # A rejected attack leaves the same combat guards in force. For an
            # accepted attack the commitment is intentionally outside this
            # probe, so the followup is labeled a standalone helper update.
            followup = machine.observe_update(False, True, not case['attackAccepted'])
            draw, = followup['draws']
            assert draw['crop'] == [0, 49, 49, 98] and draw['frame'] == 1
            assert draw['returnSite'] == '0045A256'
            assert [query['returned'] for query in followup['inputQueries']] == [0, 0, 1]
            assert followup['afterWords'][7] == 0 and followup['afterWords'][10] == 1
            if not case['attackAccepted']:
                assert followup['attackAccepted'] is False
        cases.append({'name': case['name'], 'state': case['state'],
            'baselineButtonVisible': case['buttonVisible'], 'baselineAttackAccepted': case['attackAccepted'],
            'release': released, 'nextHover': followup,
            'nextHoverScope': ('same controlled guard state after rejected release' if not case['attackAccepted']
                              else 'standalone helper update; not a next combat frame after committing an attack') if followup else None})
    return {'formatVersion': 1, 'sourceSha256': hud.SOURCE_SHA256,
        'baselinePath': BASELINE.relative_to(ROOT).as_posix(), 'baselineSha256': digest(baseline_bytes),
        'hudOraclePath': HUD_TOOL.relative_to(ROOT).as_posix(), 'hudOracleSha256': HUD_TOOL_SHA,
        'method': 'Controlled original 00433E9B guard states from the existing twelve-case button fixture. Execute actual 00459EB0 constructor and 0045A090 helper, observing original 00458B00 crop and bitmap vtable blit. Release query 00459A20 returns one; the native helper itself chooses pressed frame 2 before caller selection/enemy guards. Stop before the accepted attack body or at its rejected endpoint. A subsequent no-release, no-held, hover query executes the actual hover frame 1 path.',
        'inputBoundary': {'release': '00459A20', 'held': '004599E0', 'hover': '004599B0',
            'meaning': 'Controlled device-query values, not physical OS mouse events or a natural gameplay route. The release path does not query held or hover after a successful release.'},
        'buttonObjectWords': ['x', 'y', 'width', 'frameHeight', 'bitmapObject', 'screenObject', 'transparent',
            'released', 'disabled', 'clipped', 'hovered', 'previousHovered', 'held'],
        'resource': {'name': selection['button'], **resources[selection['button']]},
        'verification': {'cases': len(cases), 'originalGuardOutcomesMatched': len(cases),
            'releaseDraws': sum(bool(case['release']['draws']) for case in cases),
            'rejectedReleaseDraws': sum(bool(case['release']['draws']) and not case['release']['attackAccepted'] for case in cases),
            'nextHoverDraws': sum(case['nextHover'] is not None for case in cases),
            'allRuleSnapshotsUnchanged': True},
        'codeRanges': [{'start': f'{start:08X}', 'endExclusive': f'{end:08X}',
            'bytesSha256': digest(hud.pe_bytes(start, end - start))} for start, end in [
                (0x433e9b, 0x433f52), (0x459eb0, 0x459ed9), (0x459fc0, 0x45a2b1), (0x458b00, 0x458b1f)]],
        'cases': cases,
        'limits': ['No original GUI or historical display capture.',
            'Controlled states are not advertised as naturally reached gameplay.',
            'Accepted attack body is not executed; its next-hover sample is an explicitly separate helper update.',
            'Original HUD, button and other fixtures and their exporters remain unchanged.']}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    result = export()
    encoded = json.dumps(result, ensure_ascii=False, separators=(',', ':')).encode() + b'\n'
    if args.check:
        assert OUTPUT.read_bytes() == encoded, 'Fresh original button-release observations differ'
    else:
        OUTPUT.write_bytes(encoded)
    print(json.dumps({'verified': True, 'check': args.check,
        'fixtureSha256': digest(encoded), **result['verification']}, ensure_ascii=False))
