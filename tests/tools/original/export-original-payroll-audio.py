"""Observe four fixed original payroll callers and real sound-wrapper instructions.

Draft for AUDIT34 review; no target execution is part of authoring this file.
Graphics, three side-effect helpers, audio factory and COM are controlled.
COM records calls and object words only: it does not model PCM cursors, natural
completion, physical playback or Win9x device behavior. Every attempt is kept.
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
AUDIT = ROOT / "output/audit34/native"
OUTPUT = ROOT / "tests/fixtures/original-payroll-audio.json"
ENTRY = 0x423780
MAX_STAGE_BYTES = 24 * 1024 * 1024
PINS = {'assets/catalog/maps.json': '943f74824357b164ea9d94404db61ea206016a82274614a4885bcd0481bb5154',
 'assets/catalog/native-events.json': '18352768b198d55861eb22686e9e05074ee0d0edb24e50153071331b0e0d606a',
 'assets/game/objects/1f/1f54176a62a4ba956fac1064cf0194bafc25490195823dbe8a5a13a52b83ef55.wav': '1f54176a62a4ba956fac1064cf0194bafc25490195823dbe8a5a13a52b83ef55',
 'assets/game/objects/20/2002251472ac1fb7084e1b3da5507acc18559710e582101340325497af8cbf3e.bmp': '2002251472ac1fb7084e1b3da5507acc18559710e582101340325497af8cbf3e',
 'assets/game/objects/2e/2e3e89a5b560061a34c9eacf6013e3035470ad8a676e1fd05fb31fec2c52640e.wav': '2e3e89a5b560061a34c9eacf6013e3035470ad8a676e1fd05fb31fec2c52640e',
 'assets/game/objects/2f/2f0e2aa80a24742c0dc75fdc64d896c8e3a7cc6f1f4e1b5f33befc94178bc777.wav': '2f0e2aa80a24742c0dc75fdc64d896c8e3a7cc6f1f4e1b5f33befc94178bc777',
 'assets/game/objects/3d/3d130f61e0e4fc6c403bfeb1428b331b2f84602284ad0b6349cb53e7753f2ec8.bmp': '3d130f61e0e4fc6c403bfeb1428b331b2f84602284ad0b6349cb53e7753f2ec8',
 'assets/game/objects/42/42203ec7044e2b92c9db3f69043a2c05a7e549641a9bdbf7655d1a70faf1a5b2.flc': '42203ec7044e2b92c9db3f69043a2c05a7e549641a9bdbf7655d1a70faf1a5b2',
 'assets/game/objects/49/49ef9062ebc33ca47ee4446e556fac3b556a4aac0191888464aef37fb128c16f.flc': '49ef9062ebc33ca47ee4446e556fac3b556a4aac0191888464aef37fb128c16f',
 'assets/game/objects/6d/6d13b3778fe6661c562553f07267a7d906e1b18ab0a31500e46a98d2aad5ea56.bmp': '6d13b3778fe6661c562553f07267a7d906e1b18ab0a31500e46a98d2aad5ea56',
 'assets/game/objects/78/782e9a97b44ae11fac0bb8110cceb5511a6c228e6d91fa846e78828e6694aae5.flc': '782e9a97b44ae11fac0bb8110cceb5511a6c228e6d91fa846e78828e6694aae5',
 'assets/game/objects/9e/9e8ea336bb62dca694b9e49fde597b560757dd8b6c776f36c28f2d241e388abe.flc': '9e8ea336bb62dca694b9e49fde597b560757dd8b6c776f36c28f2d241e388abe',
 'assets/game/objects/b4/b48ff2ec4bbfeaa255ec301ec7afa86b6df9bc2b4773a0978481ba068b089c5b.flc': 'b48ff2ec4bbfeaa255ec301ec7afa86b6df9bc2b4773a0978481ba068b089c5b',
 'assets/game/objects/ec/ec58525d3d9df498b293bd01813b6a3bb05cdf8ad47c0a91c1cd3a33a2290b6a.bmp': 'ec58525d3d9df498b293bd01813b6a3bb05cdf8ad47c0a91c1cd3a33a2290b6a',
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
 'tests/tools/original/original-save-vectors.py': 'ad52aa177ba39cd1d10c56f1128cdeee056079d92e708a2c4ef2b3fdd0f9e107'}
CASES = [
    {"name": "salary-stable-career0-rank1", "rank": 1, "attributes": [5600, 5500, 0, 0],
     "branch": 2, "expectedModes": [0], "finalRank": 1, "masteredCount": 0, "frames": 92, "explicitDelayMs": 3140},
    {"name": "promotion-career0-rank1-to2", "rank": 1, "attributes": [6100, 6000, 0, 0],
     "branch": 0, "expectedModes": [1, 0], "finalRank": 2, "masteredCount": 0, "frames": 172, "explicitDelayMs": 6955},
    {"name": "demotion-career0-rank2-to1", "rank": 2, "attributes": [5599, 5500, 0, 0],
     "branch": 1, "expectedModes": [2, 0], "finalRank": 1, "masteredCount": 0, "frames": 154, "explicitDelayMs": 5580},
    {"name": "mastery-career0-rank4-to5", "rank": 4, "attributes": [7600, 7500, 0, 0],
     "branch": 0, "expectedModes": [1, 0], "finalRank": 5, "masteredCount": 1, "frames": 244, "explicitDelayMs": 9255},
]
for case in CASES:
    case.update(career=0, stage=6, sex=0, salaryArgument=900, specialty0Owned=1)
SOUNDS = ["install/wav/levelup.wav", "install/wav/life_low.wav", "install/wav/money.wav"]
NATIVE_RANGES = [(0x423780, 0x423B6B), (0x423B70, 0x424210), (0x424E80, 0x424F93),
                 (0x4104E0, 0x41060F), (0x410350, 0x4104D5), (0x45A300, 0x45A413)]
LIMITS = [
    "Only fixed original caller branches, visual loops and sound wrappers execute; no GUI or public gameplay route.",
    "Bitmap/FLIC allocation, load, crop, draw, map rendering and submission are controlled, not raster verification.",
    "Panel text 00424210, promotion list 00419320, rank/HUD rebuild 00408DB0 and final helper 0041C2A0 are controlled.",
    "Sleep advances only a recorded explicit-delay counter; no wall-clock or DirectSound progress is inferred.",
    "Audio factory/COM are inert; there are no PCM cursor, natural completion, speaker or Win9x device measurements.",
    "All objects retain original wrapper words, including the demotion buffer playing word until Release.",
    "Each Machine executes the existing four list initializers before its one target entry; initialization is separately declared.",
]


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def encode(value):
    return (json.dumps(value, ensure_ascii=False, sort_keys=True, indent=2) + "\n").encode("utf-8")


def write_new(path, value):
    raw = encode(value)
    assert len(raw) < 4 * 1024 * 1024, "Artifact byte limit"
    used = sum(p.stat().st_size for p in path.parent.iterdir() if p.is_file())
    assert used + len(raw) < MAX_STAGE_BYTES, "Stage byte limit"
    with path.open("xb") as stream:
        stream.write(raw)


def pin_sources():
    assert PINS, "Source pins not yet prepared"
    rows = []
    for name, expected in sorted(PINS.items()):
        raw = source_path(name).read_bytes()
        assert sha(raw) == expected, ("Changed input", name)
        rows.append({"path": name, "bytes": len(raw), "sha256": expected})
    return rows


def load_original():
    spec = importlib.util.spec_from_file_location("payroll_original", ROOT / "tests/tools/original/original-save-vectors.py")
    original = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(original)
    return original


def anchors(original):
    rows = []
    for label, address, expected in [
        ("stableMoneyPlay", 0x423A09, "e862690300"),
        ("demotionPlayDifferentSlot", 0x423A22, "8b4c2418"),
        ("demotionStopLevelupSlot", 0x423A47, "8b4c2414"),
        ("promotionPlay", 0x423A95, "e8d6680300"),
        ("promotionStop", 0x423AB6, "e825690300"),
        ("masterySameObjectPlay", 0x423AF9, "8bcee870680300"),
        ("terminalRegisterSelectionNotStackAlias", 0x423B05, "8bcee8d4680300"),
        ("releaseThreeOriginalSlots", 0x423B0C, "8d7c2414bb03000000"),
        ("playInternalStop", 0x45A397, "e844000000"),
        ("masteryFrameSleep25", 0x424F5A, "6a19ffd3"),
    ]:
        actual = original.PE.get_data(address - 0x400000, len(expected) // 2)
        assert actual.hex() == expected, (label, actual.hex())
        rows.append({"label": label, "address": address, "bytesHex": expected})
    return rows


def definitions(o):
    from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_ECX, UC_X86_REG_EDI, UC_X86_REG_ESP
    manifest = json.loads((ROOT / "framework/data/manifest.json").read_text(encoding="utf-8"))
    objects_by_hash = {row["sha256"]: row for row in manifest["objects"]}

    def resource(raw):
        name = raw.replace("\\", "/").lower()
        return next(candidate for candidate in [name, "install/" + name] if candidate in manifest["resources"])

    def media(name):
        return objects_by_hash[manifest["resources"][name]["sha256"]]["media"]

    class Probe(o.Machine):
        def __init__(self, case, journal):
            self.case, self.journal = case, journal
            self.recording = False
            self.instructions = 0
            self.deadline = time.monotonic() + 15
            self.calls, self.frames, self.layers = [], [], []
            self.phases, self.phase_records, self.sound_stack = [], [], []
            self.constructors, self.audio, self.bindings, self.coverage = [], {}, {}, {}
            self.objects, self.resources, self.destroyed = {}, [], set()
            self.clock, self.journal_bytes, self.selected_branch = 0, 0, None
            super().__init__()
            self.audio_vtable, self.graphics_vtable = 0x200F2000, 0x200F0000
            for slot in range(25):
                o.put(self.vm, self.audio_vtable + slot * 4, 0x30000200 + slot * 16)
                o.put(self.vm, self.graphics_vtable + slot * 4, 0x30000500 + slot * 16)
            self.device, self.device_handle = 0x200F9000, 0x200F9100
            o.put(self.vm, self.device, self.device_handle)
            o.put(self.vm, 0x4B61B0, self.device)
            o.put(self.vm, 0x46B08C, 0x30000100)  # Sleep only; all other imports are unplanned.
            for address, value, width in [(0x4A34B0, 1, 4), (0x4B64A2, 0, 2),
                                         (0x4B64A6, case["rank"], 2), (0x4B649E, 6, 2),
                                         (0x4B6498, 0, 2), (0x4B64E4, 0, 2),
                                         (0x4B9F14, 1, 2), (0x4B64F2, 0, 2)]:
                o.put(self.vm, address, value, width)
            for address, value in zip([0x4B6490, 0x4B6492, 0x4B648E, 0x4B6494], case["attributes"]):
                o.put(self.vm, address, value, 2)
            for index, value in enumerate([0, 0, 640, 480]):
                o.put(self.vm, 0x4B64F8 + index * 4, value)
            for address, name in [(0x20000700, "controlled-front"), (0x20000800, "controlled-back")]:
                self.objects[address] = {"kind": "bitmap", "resource": name, "width": 640, "height": 480}
                for offset, value in [(0, self.graphics_vtable), (4, 640), (8, 480)]:
                    o.put(self.vm, address + offset, value)
            self.recording = True

        def return_address(self):
            return o.get(self.vm, self.vm.reg_read(UC_X86_REG_ESP), signed=False)

        def words(self, obj):
            return [o.get(self.vm, obj + offset, signed=False) for offset in [0, 4, 8]]

        def phase(self):
            return [{key: row[key] for key in ["kind", "mode"] if key in row} for row in self.phases]

        def event(self, kind, **fields):
            assert len(self.calls) < 6000, "Per-case event limit"
            row = {"index": len(self.calls), "kind": kind, "at": self.clock,
                   "submittedFrames": len(self.frames), **fields}
            raw = (json.dumps(row, ensure_ascii=False, sort_keys=True) + "\n").encode("utf-8")
            self.journal_bytes += len(raw)
            assert self.journal_bytes < 2 * 1024 * 1024, "Per-case journal limit"
            used = sum(p.stat().st_size for p in Path(self.journal.name).parent.iterdir() if p.is_file())
            assert used + len(raw) < MAX_STAGE_BYTES - 65536, "Stage byte limit before journal write"
            self.journal.write(raw)
            self.journal.flush()
            self.calls.append(row)

        def enter_phase(self, kind, address, **fields):
            row = {"kind": kind, "address": address, "startedAt": self.clock,
                   "firstFrame": len(self.frames), "callerReturn": self.return_address(), **fields}
            self.phases.append(row)
            self.event("phaseEntry", phase=dict(row))

        def leave_phase(self, kind, address):
            row = self.phases.pop()
            assert row["kind"] == kind
            row.update(returnAddress=address, endedAt=self.clock, nextFrame=len(self.frames),
                       submittedFrames=len(self.frames) - row["firstFrame"], explicitDelayMs=self.clock - row["startedAt"])
            self.phase_records.append(row)
            self.event("phaseReturn", phase=dict(row))

        def hook(self, vm, address, size, opaque):
            self.last_address = address
            self.instructions += 1
            assert self.instructions <= 2_000_000, "Per-case instruction limit"
            if self.instructions % 1024 == 0:
                assert time.monotonic() < self.deadline, "Per-case wall-clock limit"
            if not self.recording:
                return super().hook(vm, address, size, opaque)
            assert len(self.frames) <= 512, "Per-case frame limit"
            obj = vm.reg_read(UC_X86_REG_ECX)
            native = any(start <= address < end for start, end in NATIVE_RANGES)
            if native:
                raw = bytes(vm.mem_read(address, size))
                assert raw == o.PE.get_data(address - 0x400000, size), "Executed native bytes changed"
                self.coverage.setdefault(address, {"address": address, "bytesHex": raw.hex(), "count": 0})["count"] += 1
            entries = {0x45A300: "Constructor", 0x45A330: "Load", 0x45A370: "Play", 0x45A3E0: "Stop", 0x45A310: "Release"}
            exits = {0x45A30C: "Constructor", 0x45A366: "Load", 0x45A3DD: "Play", 0x45A412: "Stop", 0x45A32E: "Release"}
            if address in entries:
                method = entries[address]
                fields = {"method": method, "address": address, "object": obj, "callerReturn": self.return_address(),
                          "objectWords": self.words(obj), "parentWrapper": self.sound_stack[-1]["method"] if self.sound_stack else None}
                if method == "Constructor":
                    assert obj not in self.constructors
                    self.constructors.append(obj)
                else:
                    assert obj in self.constructors
                if method == "Load":
                    name = resource(o.cstring(vm, self.arg(1)).decode("ascii"))
                    assert self.arg(0) == self.device and name == SOUNDS[len(self.audio)]
                    self.audio[obj] = name
                    fields.update(resource=name, device=self.arg(0))
                elif method not in ["Constructor"]:
                    fields.update(buffer=self.bindings[obj], resource=self.audio[obj])
                if method == "Play":
                    assert self.arg(0) == 0
                    fields["argument"] = self.arg(0)
                self.sound_stack.append({"method": method, "object": obj, "initialWords": self.words(obj)})
                self.event("wrapperEntry", **fields)
                return
            if address in exits:
                entry = self.sound_stack.pop()
                assert entry["method"] == exits[address]
                words = self.words(entry["object"])
                if entry["method"] == "Constructor":
                    assert words == [0, 0, 0]
                elif entry["method"] == "Release":
                    assert words[:2] == [0, 0] and words[2] == entry["initialWords"][2]
                elif entry["method"] == "Load":
                    assert words == [self.device, self.bindings[entry["object"]], 0]
                else:
                    assert words[2] == int(entry["method"] == "Play")
                self.event("wrapperReturn", address=address, **entry, objectWords=words, eax=vm.reg_read(UC_X86_REG_EAX))
                return
            if address == 0x45D450:
                assert self.sound_stack[-1]["method"] == "Load"
                owner = self.sound_stack[-1]["object"]
                name = resource(o.cstring(vm, self.arg(1)).decode("ascii"))
                assert self.arg(0) == self.device_handle and name == self.audio[owner] and owner not in self.bindings
                buffer = 0x200F3000 + len(self.bindings) * 0x100
                self.bindings[owner] = buffer
                o.put(vm, buffer, self.audio_vtable)
                self.event("controlledFactory", address=address, object=owner, buffer=buffer, resource=name,
                           deviceHandle=self.arg(0), controlledReturn=buffer)
                self.ret(value=buffer)
                return
            if 0x30000200 <= address < 0x30000390 and (address - 0x30000200) % 16 == 0:
                slot = (address - 0x30000200) // 16
                assert slot in [2, 12, 18], ("Unplanned COM method", slot)
                method = {2: "Release", 12: "Play", 18: "Stop"}[slot]
                owner = self.sound_stack[-1]["object"]
                assert self.sound_stack[-1]["method"] == method and self.arg(0) == self.bindings[owner]
                arguments = [self.arg(i) for i in range(1, 4)] if slot == 12 else []
                assert not arguments or arguments == [0, 0, 0]
                self.event("COM", method=method, slot=slot, object=owner, buffer=self.arg(0), resource=self.audio[owner],
                           arguments=arguments, controlledReturn=0, callerReturn=self.return_address(), pcmCursorModel=None)
                self.ret(16 if slot == 12 else 4)
                return
            if address in [0x4582D0, 0x458830, 0x458800]:
                assert obj not in self.objects
                assert self.arg(0) == 0x20000500
                if address == 0x458800:
                    assert [self.arg(i) for i in range(1, 4)] == [640, 480, 2]
                    row = {"kind": "bitmap", "resource": "controlled-map-capture", "width": 640, "height": 480}
                    pop = 16
                else:
                    animation = address == 0x4582D0
                    name = resource(o.cstring(vm, self.arg(3 if animation else 1)).decode("ascii"))
                    metadata = media(name)
                    row = {"kind": "animation" if animation else "bitmap", "resource": name,
                           "width": metadata["width"], "height": metadata["height"]}
                    if animation:
                        row.update(x=self.arg(1), y=self.arg(2), frameCount=metadata["frames"], frame=0)
                    pop = 20 if animation else 12
                    self.resources.append(dict(row))
                self.objects[obj] = row
                o.put(vm, obj, self.graphics_vtable)
                if row["kind"] == "animation":
                    fields = [(0xC, row["x"]), (0x10, row["y"]), (0x14, row["width"]), (0x18, row["height"]), (0x1C, 0), (0x24, row["frameCount"])]
                else:
                    fields = [(4, row["width"]), (8, row["height"])]
                for offset, value in fields:
                    o.put(vm, obj + offset, value)
                self.event("controlledGraphicsLoad", address=address, object=obj, resource=dict(row), callerReturn=self.return_address())
                self.ret(pop, value=obj)
                return
            if address == 0x458B00:
                assert obj in self.objects and self.objects[obj]["kind"] == "bitmap"
                clip = [self.arg(i) for i in range(4)]
                self.objects[obj]["clip"] = clip
                for offset, value in zip([0x18, 0x1C, 0x20, 0x24], clip):
                    o.put(vm, obj + offset, value)
                self.event("controlledBitmapClip", address=address, object=obj, clip=clip)
                self.ret(16)
                return
            if 0x30000500 <= address < 0x30000690 and (address - 0x30000500) % 16 == 0:
                slot = (address - 0x30000500) // 16
                assert slot in [1, 2, 6] and obj in self.objects, ("Unplanned graphics method", slot, obj)
                arguments = [self.arg(i) for i in range(4 if slot == 6 else 3)]
                row = dict(self.objects[obj], x=o.get(vm, vm.reg_read(UC_X86_REG_ESP) + 4), y=o.get(vm, vm.reg_read(UC_X86_REG_ESP) + 8), object=obj)
                if arguments[2] == 0x20000800:
                    self.layers.append(row)
                else:
                    assert arguments[2] in self.objects and obj == 0x20000700
                self.event("controlledBitmapDraw", slot=slot, object=obj, arguments=arguments, layer=row)
                self.ret(16 if slot == 6 else 12)
                return
            if address == 0x4585A0:
                assert obj in self.objects and self.objects[obj]["kind"] == "animation"
                frame = self.arg(0)
                assert 0 <= frame < self.objects[obj]["frameCount"]
                o.put(vm, obj + 0x1C, frame)
                self.event("controlledAnimationFrame", object=obj, frame=frame)
                self.ret(4)
                return
            if address in [0x458550, 0x458570]:
                assert obj in self.objects and self.objects[obj]["kind"] == "animation" and self.arg(0) == 0x20000800
                row = dict(self.objects[obj], object=obj, frame=o.get(vm, obj + 0x1C), x=o.get(vm, obj + 0xC), y=o.get(vm, obj + 0x10))
                self.layers.append(row)
                self.event("controlledAnimationDraw", address=address, object=obj, layer=row)
                self.ret(4 if address == 0x458550 else 8)
                return
            if address == 0x410030:
                assert [self.arg(0), self.arg(1)] == [0, 1]
                self.layers = [{"kind": "map", "resource": "controlled-map"}]
                self.event("controlledMapDraw", address=address, callerReturn=self.return_address())
                self.ret()
                return
            if address == 0x458EF0:
                assert obj == 0x20000800 and self.arg(0) == 0
                self.layers = [{"kind": "clear", "color": 0}]
                self.event("controlledClear", address=address, object=obj, color=self.arg(0))
                self.ret(4)
                return
            if address in [0x456C20, 0x456C50]:
                assert obj == 0x20000500 and len(self.frames) < 512
                row = {"index": len(self.frames), "at": self.clock, "phase": self.phase(),
                       "layers": list(self.layers), "submitAddress": address, "callerReturn": self.return_address()}
                self.event("submitFrame", frame=row)
                self.frames.append(row)
                self.layers = []
                self.ret()
                return
            if address == 0x30000100:
                delay = self.arg(0)
                assert delay in [10, 25, 500, 1000], ("Unplanned Sleep", delay)
                self.event("Sleep", milliseconds=delay, callerReturn=self.return_address())
                self.clock += delay
                self.ret(4)
                return
            if address in [0x458750, 0x458760, 0x458B20]:
                assert obj in self.objects
                self.event("controlledGraphicsOption", address=address, object=obj, argument=self.arg(0))
                self.ret(4)
                return
            if address == 0x4585C0:
                assert obj in self.objects
                self.event("controlledAnimationUpdate", object=obj)
                self.ret()
                return
            if address in [0x4584F0, 0x458860]:
                assert obj in self.objects and obj not in self.destroyed
                self.destroyed.add(obj)
                self.event("controlledGraphicsDestroy", address=address, object=obj)
                self.ret()
                return
            if address == 0x424210:
                assert self.arg(0) in [0, 1, 2] and self.arg(1) == self.case["salaryArgument"] and self.arg(2) in self.objects
                self.event("controlledPanelText", address=address, mode=self.arg(0), salary=self.arg(1), bitmap=self.arg(2))
                self.ret()  # cdecl
                return
            if address in [0x419320, 0x408DB0, 0x41C2A0]:
                fields = {"address": address, "callerReturn": self.return_address(), "rank": o.get(vm, 0x4B64A6, 2)}
                if address in [0x419320, 0x41C2A0]:
                    fields["argument"] = self.arg(0)
                self.event("controlledBusinessHelper", **fields)
                self.ret(4 if address == 0x419320 else 0, value=1 if address == 0x419320 else 0)
                return
            if address == 0x45D746:
                requested = self.arg(0)
                assert requested in [0xC, 0xB0, 0x43C]
                allocated = self.alloc(requested)
                self.event("controlledAllocate", size=requested, object=allocated)
                self.ret(value=allocated)
                return
            if address == 0x45D754:
                self.event("controlledFree", object=self.arg(0), callerReturn=self.return_address())
                self.ret()
                return
            if address == ENTRY:
                self.event("routineEntry", address=address, salaryArgument=self.arg(0))
            elif address == 0x4239EC:
                self.selected_branch = vm.reg_read(UC_X86_REG_EDI)
                self.event("selectedBranch", branch=self.selected_branch)
            elif address == 0x423B70:
                self.enter_phase("payroll", address, mode=self.arg(0), salaryArgument=self.arg(1))
            elif address == 0x42420F:
                self.leave_phase("payroll", address)
            elif address == 0x424E80:
                self.enter_phase("mastered", address)
            elif address == 0x424F92:
                self.leave_phase("mastered", address)
            elif address == 0x4104E0:
                self.enter_phase("opening", address, arguments=[self.arg(i) for i in range(5)])
            elif address in [0x4105F8, 0x41060E]:
                self.leave_phase("opening", address)
            elif address == 0x410350:
                self.enter_phase("bounce", address, arguments=[self.arg(i) for i in range(4)])
            elif address == 0x4104D4:
                self.leave_phase("bounce", address)
            elif address == 0x423B6A:
                self.event("routineReturn", address=address, rank=o.get(vm, 0x4B64A6, 2), masteredCount=o.get(vm, 0x4B64F2, 2))
            if native:
                return
            raise AssertionError(("Unplanned native or controlled boundary", hex(address)))

    return Probe


def validate(probe, o):
    case = probe.case
    assert not probe.phases and not probe.sound_stack
    assert probe.selected_branch == case["branch"]
    assert o.get(probe.vm, 0x4B64A6, 2) == case["finalRank"]
    assert o.get(probe.vm, 0x4B64F2, 2) == case["masteredCount"]
    assert len(probe.constructors) == len(probe.audio) == len(probe.bindings) == 3
    assert list(probe.audio.values()) == SOUNDS
    entries = [row for row in probe.calls if row["kind"] == "wrapperEntry"]
    explicit = [row for row in entries if row["method"] in ["Play", "Stop"] and row["parentWrapper"] is None]
    L, D, M = SOUNDS
    expected = [("Play", M, 0x423A0E), ("Stop", M, 0x423B0C)]
    if case["branch"] == 1:
        expected = [("Play", D, 0x423A2D), ("Stop", L, 0x423A50), ("Play", M, 0x423A69), ("Stop", M, 0x423B0C)]
    elif case["branch"] == 0:
        expected = [("Play", L, 0x423A9A), ("Stop", L, 0x423ABB), ("Play", M, 0x423AD4), ("Stop", M, 0x423AE6)]
        if case["masteredCount"]:
            expected += [("Play", L, 0x423B00), ("Stop", L, 0x423B0C)]
    assert [(r["method"], r["resource"], r["callerReturn"]) for r in explicit] == expected
    plays = [r for r in entries if r["method"] == "Play"]
    nested = [r for r in entries if r["method"] == "Stop" and r["parentWrapper"] == "Play"]
    assert len(plays) == len(nested) and [r["object"] for r in plays] == [r["object"] for r in nested]
    assert all(r["callerReturn"] == 0x45A39C for r in nested)
    releases = [r for r in entries if r["method"] == "Release"]
    assert [r["object"] for r in releases] == probe.constructors
    assert [r["resource"] for r in releases] == SOUNDS
    assert all(r["callerReturn"] == 0x423B22 for r in releases)
    assert [r["objectWords"][2] for r in releases] == ([0, 1, 0] if case["branch"] == 1 else [0, 0, 0])
    assert len(probe.frames) == case["frames"] and probe.clock == case["explicitDelayMs"]
    payroll = [r for r in probe.phase_records if r["kind"] == "payroll"]
    assert [r["mode"] for r in payroll] == case["expectedModes"]
    for row in payroll:
        expected_frames, expected_delay = {0: (92, 3140), 1: (80, 2815), 2: (62, 1440)}[row["mode"]]
        assert (row["submittedFrames"], row["explicitDelayMs"]) == (expected_frames, expected_delay)
        frames = probe.frames[row["firstFrame"]:row["nextFrame"]]
        counter_frames = [layer["frame"] for frame in frames for layer in frame["layers"]
                          if layer.get("resource") == "install/ani/pm0ka03.flc"]
        assert counter_frames == list(range(14))
        animation = ["install/ani/pm0ka02.flc", "install/ani/pm0kb02.flc", "install/ani/pm0kc03.flc"][row["mode"]]
        animation_frames = [layer["frame"] for frame in frames for layer in frame["layers"] if layer.get("resource") == animation]
        assert animation_frames == list(range({0: 68, 1: 55, 2: 16}[row["mode"]]))
        if row["mode"] in [1, 2]:
            assert frames[-1]["layers"] == [{"kind": "map", "resource": "controlled-map"}], "Rank-change last submit must return to map before caller Sleep1000"
        else:
            assert frames[-1]["layers"][-1]["resource"] == animation and frames[-1]["layers"][-1]["frame"] == 67
    openings = [r for r in probe.phase_records if r["kind"] == "opening"]
    assert len(openings) == len(payroll) and all((r["submittedFrames"], r["explicitDelayMs"]) == (10, 90) for r in openings)
    mastery = [r for r in probe.phase_records if r["kind"] == "mastered"]
    assert len(mastery) == case["masteredCount"]
    if mastery:
        assert (mastery[0]["submittedFrames"], mastery[0]["explicitDelayMs"]) == (72, 2300)
        level_plays = [r for r in plays if r["resource"] == L]
        assert len(level_plays) == 2 and level_plays[0]["object"] == level_plays[1]["object"]
        assert level_plays[0]["buffer"] == level_plays[1]["buffer"]
    assert probe.calls[-1]["kind"] == "routineReturn"
    for address in [ENTRY, 0x4239C0, 0x4239DF, 0x423B1D, 0x45A304, 0x45A35D, 0x45A397, 0x45A3CD, 0x45A403, 0x45A31D]:
        assert address in probe.coverage, ("Missing original instruction", hex(address))
    return {"case": case, "entry": ENTRY, "selectedBranch": probe.selected_branch,
            "calls": probe.calls, "frames": probe.frames, "phases": probe.phase_records,
            "visualTerminalFrames": [probe.frames[row["nextFrame"] - 1] for row in payroll],
            "resources": probe.resources, "finalClock": probe.clock,
            "audioObjects": [{"object": obj, "buffer": probe.bindings[obj], "resource": probe.audio[obj]} for obj in probe.constructors],
            "nativeInstructionsIncludingFourListInitializers": probe.instructions,
            "executedNativeInstructions": [probe.coverage[key] for key in sorted(probe.coverage)],
            "pcmCursorModel": None, "physicalAudioMeasured": False}


def worker(run_name, token, run_directory):
    directory = Path(run_directory).resolve()
    started = json.loads((directory / "started.json").read_text(encoding="utf-8"))
    assert started["runName"] == run_name and started["token"] == token and not (directory / "result.json").exists()
    rows, current, probe, started_targets = [], None, None, 0
    try:
        sources = pin_sources()
        original = load_original()
        static_anchors = anchors(original)
        Probe = definitions(original)
        for case in CASES:
            current, probe = case["name"], None
            with (directory / f"{current}.events.jsonl").open("xb") as journal:
                probe = Probe(case, journal)
                started_targets += 1
                probe.event("targetDispatch", address=ENTRY, case=case)
                probe.call(ENTRY, [case["salaryArgument"]])
                assert time.monotonic() < probe.deadline, "Per-case wall-clock limit"
                row = validate(probe, original)
                write_new(directory / f"{current}.json", row)
                rows.append(row)
        assert pin_sources() == sources
        fixture = {"schema": 1, "method": __doc__, "cases": rows, "anchors": static_anchors,
                   "sourcePinsSha256": sha(encode(PINS)), "limits": LIMITS}
        write_new(directory / "fixture.json", fixture)
        write_new(directory / "result.json", {"status": "recomputed", "targetRoutineRuns": started_targets,
                                              "listInitializationRoutineRuns": started_targets * 4, "fixtureSha256": sha(encode(fixture))})
    except BaseException as error:
        failure = {"status": "failed", "currentVector": current, "completedVectors": len(rows),
                   "startedTargetRoutineRuns": started_targets, "error": str(error), "traceback": traceback.format_exc()}
        if probe is not None:
            failure.update(lastAddress=probe.last_address, instructionCount=probe.instructions,
                           eip=probe.vm.reg_read(original.UC_X86_REG_EIP), clock=probe.clock,
                           submittedFrames=len(probe.frames), phase=probe.phase())
        write_new(directory / "failure.json", failure)
        raise


def prepare():
    sources = pin_sources()
    original = load_original()  # PE import only. No Machine is constructed.
    result = {"targetRoutineRuns": 0, "machineConstructions": 0, "sourcePins": sources,
              "anchors": anchors(original), "cases": CASES, "limits": LIMITS,
              "driverSha256": sha(Path(__file__).read_bytes())}
    write_new(AUDIT / "prepared.json", result)
    print(json.dumps({"prepared": str(AUDIT / "prepared.json"), "targetRoutineRuns": 0, "driverSha256": result["driverSha256"]}))


def launch(stage):
    directory = AUDIT / "runs" / stage
    prior_stage = {"generate": "development", "check": "generate"}.get(stage)
    if prior_stage:
        prior = AUDIT / "runs" / prior_stage
        completed = json.loads((prior / "completed.json").read_text(encoding="utf-8"))
        assert completed["targetRoutineRuns"] == 4
        assert (prior / "snapshot-runner.py").read_bytes() == Path(__file__).read_bytes(), "Driver changed between stages"
    if stage == "check":
        expected = OUTPUT.read_bytes()
    else:
        assert not OUTPUT.exists(), "Refusing to overwrite an existing fixture"
        expected = None
    directory.mkdir(parents=True)
    run_name, token = uuid.uuid4().hex, str(uuid.uuid4())
    source = Path(__file__).read_bytes()
    with (directory / "snapshot-runner.py").open("xb") as stream:
        stream.write(source)
    write_new(directory / "started.json", {"runName": run_name, "token": token, "stage": stage,
                                           "startedAtUtc": datetime.now(timezone.utc).isoformat(),
                                           "maxTargetRuns": 4, "timeoutSeconds": 90})
    print(f"Native payroll evidence logs: {directory}", flush=True)
    try:
        sources = pin_sources()
        write_new(directory / "provenance.json", {
            "runner": {"path": Path(__file__).relative_to(ROOT).as_posix(), "sha256": sha(source)},
            "interpreter": {"path": sys.executable, "sha256": sha(Path(sys.executable).read_bytes())},
            "sources": sources, "cases": CASES, "limits": LIMITS})
        with (directory / "worker.stdout.txt").open("xb") as stdout, (directory / "worker.stderr.txt").open("xb") as stderr:
            result = subprocess.run([sys.executable, "-B", str(Path(__file__).resolve()), "--worker", run_name,
                                     "--token", token, "--run-dir", str(directory)], cwd=ROOT,
                                    stdin=subprocess.DEVNULL, stdout=stdout, stderr=stderr, timeout=90,
                                    creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        assert result.returncode == 0, f"Worker failed {result.returncode}; preserve logs and stop"
        assert pin_sources() == sources and Path(__file__).read_bytes() == source
        encoded = (directory / "fixture.json").read_bytes()
        if prior_stage:
            assert encoded == (AUDIT / "runs" / prior_stage / "fixture.json").read_bytes(), "Independent stage differs"
        if stage == "check":
            assert OUTPUT.read_bytes() == expected == encoded
        elif stage == "generate":
            with OUTPUT.open("xb") as stream:
                stream.write(encoded)
        summary = {"status": {"development": "development", "generate": "written", "check": "checked"}[stage],
                   "targetRoutineRuns": 4, "listInitializationRoutineRuns": 16,
                   "path": OUTPUT.relative_to(ROOT).as_posix(), "sha256": sha(encoded), "logs": str(directory)}
        write_new(directory / "completed.json", summary)
        print(json.dumps(summary))
    except BaseException as error:
        write_new(directory / "supervisor-failure.json", {"status": "failed", "error": str(error), "traceback": traceback.format_exc()})
        raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--prepare", action="store_true")
    group.add_argument("--stage", choices=["development", "generate", "check"])
    group.add_argument("--worker", help=argparse.SUPPRESS)
    parser.add_argument("--token", help=argparse.SUPPRESS)
    parser.add_argument("--run-dir", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.worker:
        assert args.token and args.run_dir
        worker(args.worker, args.token, args.run_dir)
    else:
        assert not args.token and not args.run_dir
        if args.prepare:
            prepare()
        else:
            launch(args.stage)


if __name__ == "__main__":
    main()
