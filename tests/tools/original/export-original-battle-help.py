"""Observe original HELP submissions and its real combat caller without GUI.

Only graphics/audio/input device boundaries are inert. Original HELP, FLC
clocks/reset, caller timers, combat state and RNG execute in isolated x86.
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
OUTPUT = ROOT / 'tests/fixtures/original-battle-help.json'
OBSERVER = ROOT / 'tests/tools/original/export-original-battle-phase-draws.py'
BASELINE = ROOT / 'tests/fixtures/original-battle.json'
SPEC = importlib.util.spec_from_file_location('help_phase_observer', OBSERVER)
phase = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(phase)
hud, original = phase.hud, phase.original
PINS = {
    'source': 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0',
    'observer': '836d044bb45ba9712deb5e7b168c30a27d6f5b3b27b654ced101c9dc2daeb5e4',
    'baseline': 'fcb57b1a1d54b99b6f9040ee91ed7c0a6dbb3c5f06ca640355856243fae6a0c2',
}


def digest(value):
    return hashlib.sha256(value).hexdigest()


def help_resources():
    manifest = json.loads((ROOT / 'framework/data/manifest.json').read_bytes())
    objects = {item['sha256']: item['path'] for item in manifest['objects']}
    out = []
    for index in range(10):
        pointer = struct.unpack('<I', hud.pe_bytes(0x483214 + index * 4, 4))[0]
        raw_name = original.PE.get_string_at_rva(pointer - 0x400000).decode('gbk')
        name = 'install/' + raw_name.replace('\\', '/').lower().lstrip('./')
        sha = manifest['resources'][name]['sha256']
        raw = (source_path(objects[sha])).read_bytes()
        assert digest(raw) == sha
        size, kind, frames, width, height, depth, flags, interval = struct.unpack_from('<IHHHHHHI', raw, 0)
        assert size == len(raw) and kind == 0xaf12 and depth == 8
        metadata = {'resource': name, 'x': 0, 'y': 0, 'width': width, 'height': height,
                    'frameCount': frames, 'interval': interval, 'transparent': 1}
        assert metadata == original.RULES['rendering']['effectOverlays'][index]
        out.append({'index': index, 'pathPointer': f'{pointer:08X}', 'sourceSha256': sha,
                    'sourceBytes': len(raw), 'metadata': metadata})
    assert hud.pe_bytes(0x430a89, 2) == b'\x6a\x01'
    return out


class HelpMachine(phase.PhaseMachine):
    def __init__(self, help_sources, help_schedule, selected, *args, caller_frame=None):
        self.help_sources = help_sources
        self.help_schedule = help_schedule
        self.caller_frame = caller_frame
        self.help_active = False
        self.help_index = -1
        self.help_frames = []
        self.help_entry = None
        self.help_exit = None
        self.help_submissions = []
        self.caller_entries = []
        self.caller_submissions = []
        self.help_return_logged = False
        self.result_deadlines = []
        self.interposed = False
        self.helper_only = False
        self.help_objects = {}
        self.enemy_name_initializing = False
        self.enemy_name_loads = []
        self.enemy_name_object = 0x200f5100
        selection, sources = hud.resources_from_pe()
        super().__init__(selection, sources, selected, *args)
        self.native_sources = sources
        vm = self.vm
        # These two real caller objects were anonymous/inert in the inherited
        # observer. Realize them here without changing its old implementation.
        manifest = json.loads((ROOT / 'framework/data/manifest.json').read_bytes())
        marker_pointer = struct.unpack('<I', hud.pe_bytes(0x4831e0, 4))[0]
        marker_name = 'install/' + original.PE.get_string_at_rva(marker_pointer - 0x400000).decode('gbk').replace('\\', '/').lower()
        marker_sha = manifest['resources'][marker_name]['sha256']
        marker_path = next(item['path'] for item in manifest['objects'] if item['sha256'] == marker_sha)
        marker_raw = (source_path(marker_path)).read_bytes()
        assert digest(marker_raw) == marker_sha
        sources[marker_name] = {'sourceSha256': marker_sha, 'width': struct.unpack_from('<i', marker_raw, 18)[0],
                               'height': struct.unpack_from('<i', marker_raw, 22)[0]}
        self.marker_object = self.bitmap(0x200c6300, marker_name)
        original.put(vm, 0x4ba434, self.marker_object)
        self.extra_categories[marker_name] = 'helpMarker'
        self.marker_source = {'pointerTable': '004831E0', 'pathPointer': f'{marker_pointer:08X}',
                             'resource': marker_name, **sources[marker_name], 'transparentIndex': 1,
                             'constructorCall': '0042F558', 'keyCall': '0042F56E'}
        assert hud.pe_bytes(0x42f561, 2) == b'\x6a\x01'
        state_before = self.gameplay_state()
        context = vm.context_save()
        self.phase_initializing = self.enemy_name_initializing = True
        vm.reg_write(original.UC_X86_REG_EAX, self.enemy_name_object)
        vm.reg_write(original.UC_X86_REG_EBX, 0)
        # Exact original constructor -> color/font -> clear -> name load span.
        vm.emu_start(0x433b6e, 0x433be8, count=1000000)
        assert vm.reg_read(original.UC_X86_REG_EIP) == 0x433be8
        assert len(self.enemy_name_loads) == 1
        self.enemy_name_initializing = self.phase_initializing = False
        vm.context_restore(context)
        assert self.gameplay_state() == state_before
        for item in help_sources:
            index, track = item['index'], item['metadata']
            obj = 0x20080000 + index * 0x1000
            original.put(vm, 0x4ba5e8 + index * 4, obj)
            self.tracks[f'help{index}'] = (obj, track)
            self.help_objects[obj] = index
            for off, value in [(0, 0x20000000), (0xc, 0), (0x10, 0), (0x1c, 0),
                               (0x24, track['frameCount']), (0x28, 0), (0x30, 1), (0x34, track['interval'])]:
                original.put(vm, obj + off, value)
        for address in [0x432de0, 0x432e02, 0x432e66, 0x432eef, 0x432f02,
                        0x4585a0, 0x433ce6, 0x433ceb, 0x43439c, 0x4343ad]:
            vm.hook_add(original.UC_HOOK_CODE, self.hook, begin=address, end=address)

    def enemy_name_state(self):
        names = ['bitmap', 'x', 'y', 'scrollStep', 'backingHeight', 'width', 'viewportHeight',
                 'scrollY', 'cursorY', 'color', 'unused']
        return dict(zip(names, [original.get(self.vm, self.enemy_name_object + i * 4) for i in range(11)], strict=True))

    def observe_bitmap(self, vm):
        obj = vm.reg_read(original.UC_X86_REG_ECX)
        if self.enemy_name_loads and obj == original.get(vm, self.enemy_name_object, signed=False):
            sp = vm.reg_read(original.UC_X86_REG_ESP)
            crop = [original.get(vm, obj + off) for off in [0x18, 0x1c, 0x20, 0x24]]
            load = self.enemy_name_loads[0]
            self.event('enemyName', kind='bitmap', x=original.get(vm, sp + 4), y=original.get(vm, sp + 8),
                crop=crop, width=crop[2] - crop[0], height=crop[3] - crop[1], text=load['text'],
                bytesHex=load['bytesHex'], font=copy.deepcopy(load['font']), textObject=self.enemy_name_state(),
                helper='0045BA70', callerReturnSite=self.enemy_name_draw_return, returnSite=f'{original.get(vm, sp, signed=False):08X}')
            return
        return super().observe_bitmap(vm)

    def gameplay_state(self):
        vm = self.vm
        state = self.snap(original.FRAME_FIELDS)
        state.update(cards=self.cards(), selected=[bool(v) for v in vm.mem_read(0x4ba668, 5)],
                     cardX=[original.get(vm, 0x4ba658 + i * 2, 2) for i in range(5)],
                     tracks={name: [original.get(vm, obj + off) for off in [0x1c, 0x28, 0x30, 0xc, 0x10]]
                             for name, (obj, _) in self.tracks.items() if not name.startswith('help')})
        return state

    def help_track_state(self, index):
        obj, _ = self.tracks[f'help{index}']
        return [original.get(self.vm, obj + off) for off in [0x1c, 0x28, 0x30, 0xc, 0x10]]

    def caller_timers(self):
        return {'wallClock': self.clock,
                'sampledIterationClock': original.get(self.vm, self.stack + 0x10, signed=False),
                'resultSince': original.get(self.vm, self.stack + 0x24, signed=False),
                'resultStarted': bool(original.get(self.vm, self.stack + 0x14)),
                'exitRequested': bool(original.get(self.vm, self.stack + 0x20))}

    def hook(self, vm, address, size, data):
        if not self.active:
            return super().hook(vm, address, size, data)
        sp = vm.reg_read(original.UC_X86_REG_ESP)
        caller = original.get(vm, sp, signed=False)
        obj = vm.reg_read(original.UC_X86_REG_ECX)
        if obj == self.enemy_name_object:
            if address in [0x45bd90, 0x45ba70]:
                if address == 0x45ba70:
                    assert caller == 0x433d08
                    self.enemy_name_draw_return = f'{caller:08X}'
                return  # Run original clear/crop/key/blit, not the inherited stub.
            if address == 0x45bae0:
                assert self.enemy_name_initializing and self.current_text_load is None
                raw = phase.cstring(vm, original.get(vm, sp + 4, signed=False))
                self.current_text_load = {'text': raw.decode('gbk'), 'bytesHex': raw.hex(),
                    'pathPointer': f'{original.get(vm, sp + 4, signed=False):08X}', 'returnSite': f'{caller:08X}',
                    'textObjectBefore': self.enemy_name_state(),
                    'font': copy.deepcopy(self.fonts[original.get(vm, obj, signed=False)]),
                    'metricRequests': [], 'extentRequests': [], 'conditionalTextDraws': []}
                return
        if address == 0x45bcf5 and self.enemy_name_initializing and self.current_text_load is not None:
            self.current_text_load['textObjectAfter'] = self.enemy_name_state()
            self.enemy_name_loads.append(self.current_text_load)
            self.current_text_load = None
            return
        if address == 0x433ce6:
            self.caller_entries.append({'frameIndex': len(self.rows), 'stage': 'before-help-call',
                'timers': self.caller_timers(), 'state': self.gameplay_state(),
                'draws': copy.deepcopy(self.draws_observed)})
        elif address == 0x432de0:
            assert not self.help_active
            self.help_active = True
            self.help_initial_clock = self.clock
            self.help_entry = {'wallClock': self.clock, 'returnSite': f'{caller:08X}',
                               'state': self.gameplay_state(), 'sounds': self.sounds[:], 'soundStops': self.sound_stops[:],
                               'timers': None if self.helper_only else self.caller_timers()}
        elif address == 0x432e02:
            self.help_index += 1
            assert self.help_index < len(self.help_schedule), 'HELP did not return on the supplied schedule'
            self.clock = self.help_initial_clock + self.help_schedule[self.help_index]['elapsedMs']
            self.record = True
            self.help_page_before = vm.reg_read(original.UC_X86_REG_EBX) & 0xff
            self.help_draw_start = len(self.draws_observed)
            self.help_state_before = self.gameplay_state()
            self.help_track_before = self.help_track_state(self.help_page_before)
        elif address == 0x432e66:
            self.event('helpAdvance', page=self.help_page_before,
                       before=self.help_track_state(self.help_page_before), returnSite='00432E6B')
        elif address == 0x4585a0 and self.help_active:
            obj = vm.reg_read(original.UC_X86_REG_ECX)
            page_index = self.help_objects[obj]
            self.event('helpReset', page=page_index, targetFrame=original.get(vm, sp + 4),
                       before=self.help_track_state(page_index), returnSite=f'{caller:08X}')
        elif address == 0x458ef0 and not self.in_bonus and vm.reg_read(original.UC_X86_REG_ECX) == 0x200f4000:
            self.event('clear', color=original.get(vm, sp + 4), returnSite=f'{caller:08X}')
        elif address in [0x459a20, 0x459b60] and self.help_active:
            assert caller == (0x432e94 if address == 0x459a20 else 0x432eb3)
            kind = 'mouse' if address == 0x459a20 else 'enter'
            value = int(self.help_schedule[self.help_index]['input'] == kind)
            self.event('helpInput', kind=kind, returned=value, helper=f'{address:08X}', returnSite=f'{caller:08X}')
            self.ret(16 if kind == 'mouse' else 4, value)
            return
        elif address == 0x459b60 and caller == 0x433cc6 and self.caller_frame is not None:
            value = int(not self.interposed and len(self.rows) == self.caller_frame)
            if value:
                self.interposed = True
            self.event('helpEntryInput', kind='F1', returned=value, returnSite=f'{caller:08X}', key=original.get(vm, sp + 4))
            self.ret(4, value)
            return
        elif address == 0x432eef:
            state_after = self.gameplay_state()
            assert self.help_state_before == state_after
            self.help_frames.append({'index': self.help_index, 'time': self.clock,
                'input': self.help_schedule[self.help_index]['input'],
                'pageBefore': self.help_page_before, 'pageAfter': vm.reg_read(original.UC_X86_REG_EBX) & 0xff,
                'trackBefore': self.help_track_before, 'trackAfter': self.help_track_state(self.help_page_before),
                'draws': copy.deepcopy(self.draws_observed[self.help_draw_start:]),
                'gameplayAndRngUnchanged': True, 'callerTimers': None if self.helper_only else self.caller_timers()})
        elif address == 0x432f02:
            self.help_exit = {'wallClock': self.clock, 'state': self.gameplay_state(),
                              'sounds': self.sounds[:], 'soundStops': self.sound_stops[:],
                              'timers': None if self.helper_only else self.caller_timers()}
            assert self.help_entry['state'] == self.help_exit['state']
            assert self.help_entry['sounds'] == self.help_exit['sounds']
            assert self.help_entry['soundStops'] == self.help_exit['soundStops']
            self.help_active = False
        elif address == 0x433ceb and self.interposed and not self.help_return_logged:
            self.help_return_logged = True
            self.caller_entries.append({'frameIndex': len(self.rows), 'stage': 'after-help-return',
                'timers': self.caller_timers(), 'state': self.gameplay_state(),
                'drawsSinceLastHelpSubmit': copy.deepcopy(self.draws_observed[self.help_draw_start:])})
        elif address in [0x43439c, 0x4343ad] and self.interposed:
            self.result_deadlines.append({'frameIndex': len(self.rows), 'instruction': f'{address:08X}',
                                          'timers': self.caller_timers()})
        result = super().hook(vm, address, size, data)
        if address in [0x4345c8, 0x4345f3] and self.interposed:
            draws = copy.deepcopy(self.draws_observed)
            last_clear = max(i for i, draw in enumerate(draws) if draw['category'] == 'clear')
            self.caller_submissions.append({'frameIndex': len(self.rows) - 1,
                'timers': self.caller_timers(), 'returnSite': f'{address:08X}',
                'actualDrawStream': draws, 'effectiveDrawsSinceLastClear': draws[last_clear:],
                'totalClearCalls': sum(draw['category'] == 'clear' for draw in draws),
                'totalSubmitCalls': sum(draw['category'] == 'submit' for draw in draws)})
        return result

    def run_help(self):
        self.helper_only = True
        self.record = True
        self.draws_observed = []
        self.draw_order = 0
        self.call(0x432de0)
        assert len(self.help_frames) == len(self.help_schedule) and self.help_exit is not None
        self.validate_help_frames()
        return {'schedule': self.help_schedule, 'entry': self.help_entry, 'frames': self.help_frames,
                'exit': self.help_exit, 'helpTracksAfter': {f'help{i}': self.help_track_state(i) for i in range(10)}}

    def validate_help_frames(self):
        for frame in self.help_frames:
            draws = [d for d in frame['draws'] if d['category'] == 'animation']
            submits = [d for d in frame['draws'] if d['category'] == 'submit']
            assert len(draws) == len(submits) == 1
            assert draws[0]['name'] == f'help{frame["pageBefore"]}' and draws[0]['order'] < submits[0]['order']
            assert submits[0]['returnSite'] == '00432EEF'
            if frame['pageBefore'] != frame['pageAfter']:
                resets = [d for d in frame['draws'] if d['category'] == 'helpReset']
                assert len(resets) == 1 and resets[0]['page'] == frame['pageAfter']
                assert draws[0]['order'] < resets[0]['order'] < submits[0]['order']
        assert self.help_frames[-1]['pageBefore'] == 8 and self.help_frames[-1]['pageAfter'] == 9


def project_old(frame):
    value = copy.deepcopy(frame)
    value['after']['tracks'] = {k: v for k, v in value['after']['tracks'].items() if not k.startswith('help')}
    value['after']['layers'] = [layer for layer in value['after']['layers'] if not layer[0].startswith('help')]
    return value


def project_prior_evidence(value):
    """Remove only added callers and mechanically shifted draw-order labels."""
    if isinstance(value, list):
        return [project_prior_evidence(item) for item in value
                if not isinstance(item, dict) or item.get('category') not in ['enemyName', 'helpMarker']]
    if isinstance(value, dict):
        return {key: project_prior_evidence(item) for key, item in value.items()
                if key not in ['order', 'completionEvidence', 'callerNameSource', 'callerMarkerSource',
                               'install/pm0e/pm0ehh.bmp']}
    return value


def export(sample=False):
    assert digest(original.SOURCE.read_bytes()) == PINS['source']
    assert digest(OBSERVER.read_bytes()) == PINS['observer']
    assert digest(BASELINE.read_bytes()) == PINS['baseline']
    baseline = json.loads(BASELINE.read_bytes())
    sources = help_resources()
    helper_cases = []
    common = baseline['sequences'][0]
    specs = [('enter-all-nine-pages-same-clock', [{'elapsedMs': 1, 'input': 'enter'} for _ in range(9)]),
             ('mouse-all-nine-pages-same-clock', [{'elapsedMs': 1, 'input': 'mouse'} for _ in range(9)]),
             ('timeout-before-and-equality', [{'elapsedMs': t, 'input': 'none'} for t in [1, 9999, 10000, *range(20000, 90001, 10000)]]),
             ('animated-input-exits', [{'elapsedMs': 72, 'input': 'none'}, {'elapsedMs': 144, 'input': 'enter'}]
                 + [{'elapsedMs': 216 + i * 72, 'input': 'mouse' if i % 2 == 0 else 'enter'} for i in range(8)])]
    for name, schedule in specs:
        machine = HelpMachine(sources, schedule, [], 3, common['input'], common['persistent'], 100, 'none', 1)
        helper_cases.append({'name': name, 'seed': 3, 'input': common['input'], 'persistent': common['persistent'], **machine.run_help()})
        print(f'Observed HELP {name}: {len(machine.help_frames)} submissions', flush=True)

    sequence = baseline['sequences'][3]
    expected = list(hud.expanded_frames(baseline, sequence, len(sequence['frames'])))
    parameters = {key: sequence[key] for key in ['seed', 'input', 'persistent', 'step', 'mode']}
    onset = next(i for i, row in enumerate(expected) if row['after']['resultStarted'])
    enter_frame = onset + 1
    control = HelpMachine(sources, [], [onset, enter_frame, len(expected) - 1], *parameters.values(), len(expected) + 1)
    control_result = control.run()
    assert [project_old(frame) for frame in control_result['frames']] == expected
    for key in ['finished', 'bonuses', 'settled']:
        assert control_result[key] == sequence[key]
    print(f'Unmodified caller control: all {len(expected)} complete original frames unchanged', flush=True)

    schedule = [{'elapsedMs': t, 'input': 'none'} for t in [1, 9999, 10000, *range(20000, 90001, 10000)]]
    machine = HelpMachine(sources, schedule, [onset, enter_frame, enter_frame + 1],
                          *parameters.values(), len(expected) + 2, caller_frame=enter_frame)
    result = machine.run()
    assert machine.interposed and machine.help_exit is not None
    machine.validate_help_frames()
    assert [project_old(frame) for frame in result['frames'][:enter_frame]] == expected[:enter_frame]
    assert machine.help_entry['timers']['sampledIterationClock'] == expected[enter_frame]['time']
    assert machine.help_entry['timers']['resultSince'] == expected[onset]['time']
    assert machine.help_entry['timers']['resultSince'] == machine.help_exit['timers']['resultSince']
    assert machine.help_entry['timers']['sampledIterationClock'] == machine.help_exit['timers']['sampledIterationClock']
    assert machine.help_exit['wallClock'] - machine.help_entry['wallClock'] == 90000
    assert result['finished'] and len(result['frames']) == enter_frame + 2
    assert [row['instruction'] for row in machine.result_deadlines] == ['0043439C', '0043439C', '004343AD']
    for key in ['bonuses', 'settled']:
        assert result[key] == sequence[key]
    assert len(machine.caller_entries) == 2 and len(machine.caller_submissions) == 2
    resumed, following = machine.caller_submissions
    last_help_submit = max(i for i, draw in enumerate(resumed['actualDrawStream'])
                           if draw['category'] == 'submit' and draw['returnSite'] == '00432EEF')
    continuation = resumed['actualDrawStream'][last_help_submit + 1:]
    assert not any(draw['category'] in ['clear', 'background'] for draw in continuation)
    assert continuation[-1]['category'] == 'submit' and continuation[-1]['returnSite'] == '004345C8'
    assert sum(draw['category'] == 'submit' for draw in continuation) == 1
    assert resumed['timers']['wallClock'] == machine.help_frames[-1]['time'] == 170100
    assert following['timers']['wallClock'] == following['timers']['sampledIterationClock'] == 170200
    assert following['timers']['resultSince'] == resumed['timers']['resultSince'] == 80000
    assert resumed['totalSubmitCalls'] == len(machine.help_frames) + 1
    assert following['totalSubmitCalls'] == following['totalClearCalls'] == 1
    assert sum(draw['category'] == 'enemyName' for draw in continuation) == 1
    assert not any(draw['category'] == 'helpMarker' for draw in continuation)
    assert sum(draw['category'] == 'helpMarker' for draw in following['actualDrawStream']) == 1
    assert sum(draw['category'] == 'enemyName' for draw in following['actualDrawStream']) == 1
    last_help_image = next(draw for draw in machine.help_frames[-1]['draws'] if draw['category'] == 'animation')
    assert last_help_image['name'] == 'help8' and last_help_image['resource'] == 'install/pm0e/hgf09.flc'
    last_help_image = {**last_help_image, 'width': 640, 'height': 480, 'transparentIndex': 1}
    caller_case = {'name': 'sequence-3-result-F1-long-help', 'sequenceIndex': 3, **parameters,
        'originalResultEntryFrame': onset, 'helpEntryFrame': enter_frame,
        'matchedCompletePrefixFrames': enter_frame, 'controlCompleteMatchedFrames': len(expected),
        'schedule': schedule, 'helpEntry': machine.help_entry, 'helpFrames': machine.help_frames,
        'helpExit': machine.help_exit, 'callerEvents': machine.caller_entries,
        'resultDeadlineEvents': machine.result_deadlines, 'frames': machine.hud_frames,
        'lastHelpImage': last_help_image, 'callerSubmissions': machine.caller_submissions,
        'sameIterationAfterHelpDraws': continuation,
        'sameIterationAfterHelpClearCalls': 0,
        'callerNameSource': machine.enemy_name_loads[0], 'callerMarkerSource': machine.marker_source,
        'submissionStages': [{'stage': 'help', 'helpFrameIndex': frame['index'], 'time': frame['time'],
                              'drawnPage': frame['pageBefore'], 'acceptedPage': frame['pageAfter']}
                             for frame in machine.help_frames]
            + [{'stage': 'resumed-caller', 'frameIndex': resumed['frameIndex'], 'time': resumed['timers']['wallClock']},
               {'stage': 'following-caller', 'frameIndex': following['frameIndex'], 'time': following['timers']['wallClock']},
               {'stage': 'first-reward-wrapper', 'time': machine.reward_first['time']}],
        'finalFrameCount': len(result['frames']), 'finished': result['finished'],
        'bonuses': result['bonuses'], 'settled': result['settled'], 'firstReward': machine.reward_first}
    print(f'F1 caller: {enter_frame} exact old prefix frames, {len(machine.help_frames)} HELP submissions; final outer frames {len(result["frames"])}', flush=True)
    value = {'formatVersion': 1, 'sourceSha256': PINS['source'], 'baselinePath': BASELINE.relative_to(ROOT).as_posix(),
        'baselineSha256': PINS['baseline'], 'observerPath': OBSERVER.relative_to(ROOT).as_posix(), 'observerSha256': PINS['observer'],
        'method': 'Original HELP 00432DE0 executes through each submit and return. Original full combat sequence 3 executes unchanged as control; a second execution supplies F1 through actual 00433CC1 input polling only after naturally reaching Result, then allows the entire original caller to resume.',
        'resources': machine.native_sources, 'helpSources': sources, 'helperCases': helper_cases, 'callerCases': [caller_case],
        'verification': {'controlMatchedFrames': len(expected), 'injectedCallerMatchedPrefixFrames': enter_frame,
            'helperSubmittedFrames': sum(len(case['frames']) for case in helper_cases), 'callerHelpSubmittedFrames': len(machine.help_frames),
            'matchedFrameFields': baseline['frameFields'], 'matchedTopLevelFields': ['time', 'select', 'attack'],
            'matchedSettlementFields': ['bonuses', 'settled']},
        'limits': ['No original GUI or historical GDI/font pixels. Bitmap and FLC raster device boundaries remain inert.',
            'Extra HELP objects are initialized from original path-table entries and verified raw FLC header metadata; FLC tick/reset code executes unchanged.',
            'All old state/RNG/tracks/layers/sounds are compared before F1, and in a complete unmodified control. Post-F1 execution is an input intervention, not claimed equal to the no-help clock stream.',
            'The caller HELP draw list includes all screen clears and multiple submissions. Its final combat submit continues after the last help submit without clearing the background; consumers must preserve that sequence rather than replacing it with only the last help illustration.']}
    # The whole previous fixture is pinned, not selected gameplay scalars.
    # Removing the two added categories and their source metadata, and ignoring
    # order numbers shifted by these inserted calls, must recover every old
    # draw, helper frame, caller frame, timer, track, sound, RNG and settlement.
    prior_projection = digest(json.dumps(project_prior_evidence(value), ensure_ascii=False,
                                        sort_keys=True, separators=(',', ':')).encode())
    assert prior_projection == '0d23b2d6daa5f60b2c360dee03bfb7eaf325b7965fec13451855f75785e5bf4f', prior_projection
    value['completionEvidence'] = {
        'priorFixtureSha256': 'be5437d4514eb3513d85d8f770a0a878ae499472a90e8e7c889644173dcc49c5',
        'priorProjectionSha256': prior_projection,
        'addedCategories': ['helpMarker', 'enemyName'],
        'projection': 'Delete only the two added draw categories, their source metadata/resource, and mechanically shifted order fields; all other prior fixture fields remain byte-equivalent under canonical JSON.',
        'marker': 'Original 00433CB6 draws DAT_004BA434 before F1/HELP. The 0042F558 constructor source and 0042F56E destination transparency key are pinned; the actual bitmap call/crop/position is captured.',
        'enemyName': 'Execute original 00433B6E..00433BE8 constructor/font/color/text load, then original 0045BA70 crop/key/blit at 00433D03 after HELP/HP/actors. Record actual name bytes, object geometry, font calls and bitmap submissions.',
        'fonts': 'Original GDI requests execute with the frozen deterministic inert measurement boundary. This is not a claim of historical glyph rasterization.'}
    return value


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    parser.add_argument('--sample', action='store_true')
    args = parser.parse_args()
    value = export(args.sample)
    encoded = json.dumps(value, ensure_ascii=False, separators=(',', ':')).encode() + b'\n'
    target = ROOT / 'output/audit28/help-sample.json' if args.sample else OUTPUT
    if args.check:
        assert target.read_bytes() == encoded, 'Fresh HELP observations differ from frozen evidence'
    else:
        target.write_bytes(encoded)
    print(json.dumps({'verified': True, 'check': args.check, 'sha256': digest(encoded), **value['verification']}))
