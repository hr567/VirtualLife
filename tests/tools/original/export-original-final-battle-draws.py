"""Record final-battle numbers, hand cards and selected/hover FLIC submissions.

The guarded original recorder supplies unchanged gameplay, input and clock
baselines. Its complete old state/RNG observations must still match. Numeric
formatting executes the original helper and CRT. The ten independent highlight
objects use freshly observed original constructor arguments and original FLC
headers instead of the old recorder's generic 10-frame/71-ms device objects.
Original animation tick/reset instructions execute; surface uploads stay inert.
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
BASELINE = ROOT / "tests/fixtures/original-final-battle.json"
RECORDER = ROOT / "tests/tools/original/original-final-battle-vectors.py"
CONSTRUCTOR = ROOT / "framework/tools/extraction/final_battle_runtime.py"
OUTPUT = ROOT / "tests/fixtures/original-final-battle-draws.json"
PINS = {
    "source": "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0",
    "baseline": "e4c49853d59bc36b674a027fec3c595e0be2e425530f7dfc317cfd16a104b8ee",
    "recorder": "fd6d66dd8f072c5e541a3039cd1a8abd2f7852cad4c4e7b69557a9356f9553bc",
    "constructor": "bf32f6bcc643a4314f97f6aed0d459de12657d048e2c6ea9b84870109987c2cc",
}


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result


for key, path in [("baseline", BASELINE), ("recorder", RECORDER), ("constructor", CONSTRUCTOR)]:
    assert digest(path.read_bytes()) == PINS[key], (key, "frozen source changed")
original = module("original_final_draw_baseline", RECORDER)
assert digest(original.SOURCE.read_bytes()) == PINS["source"]
PE_MEMORY = original.PE.get_memory_mapped_image()
constructor = module("original_final_draw_constructor", CONSTRUCTOR)
from unicorn import UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_ECX, UC_X86_REG_ESP, UC_X86_REG_EIP, UC_X86_REG_ESI, UC_X86_REG_EDI

MANIFEST = json.loads((ROOT / "framework/data/manifest.json").read_text(encoding="utf8"))
OBJECTS = {item["sha256"]: item for item in MANIFEST["objects"]}
HIGHLIGHTS = list(range(0x4e64a0, 0x4e64c8, 4))


def resource(value):
    relative = value.replace("\\", "/").lower()
    choices = [relative, "install/" + relative, "cd/data/" + relative, "cd/" + relative]
    path = next(candidate for candidate in choices if candidate in MANIFEST["resources"])
    obj = OBJECTS[MANIFEST["resources"][path]["sha256"]]
    result = {"resource": path, "assetPath": path, **obj["media"]}
    if result["kind"] in ("flc", "fli"):
        speed = result["speedRaw"]
        result.update(frameCount=result["frames"], frameDurationMs=(speed * 1000 + 69) // 70 if result["kind"] == "fli" else speed)
    return result


def file_evidence(path):
    sha = MANIFEST["resources"][path]["sha256"]
    raw = (source_path(OBJECTS[sha]["path"])).read_bytes()
    assert digest(raw) == sha
    return raw, {"resource": path, "sourceSha256": sha, "sourceBytes": len(raw)}


def constructor_evidence():
    observed = constructor.capture(original.PE, resource)
    assert observed == original.RULES["runtimeObjects"], "fresh original constructor changed"
    selected = {}
    for pointer in HIGHLIGHTS:
        meta = observed[f"0x{pointer:08x}"]
        raw, evidence = file_evidence(meta["resource"])
        declared, magic, frames, width, height = struct.unpack_from("<IHHHH", raw)
        speed = struct.unpack_from("<I", raw, 16)[0]
        assert magic == 0xaf12 and frames == meta["frameCount"] == 2
        assert (width, height, speed) == (meta["width"], meta["height"], meta["frameDurationMs"])
        selected[f"0x{pointer:08x}"] = {
            "constructor": "0043FD10", "animationConstructor": "004582D0", "pointer": f"0x{pointer:08x}",
            "constructorArguments": copy.deepcopy(meta), **evidence,
            "flcHeader": {"declaredBytes": declared, "magic": "AF12", "frames": frames,
                          "width": width, "height": height, "speedMs": speed, "first128BytesSha256": digest(raw[:128])},
            "initializedFields": {"frame": 0, "previousFrame": 0, "lastTick": 0, "first": True},
        }
    return selected


def cstring(vm, address):
    result = bytearray()
    for offset in range(128):
        value = bytes(vm.mem_read(address + offset, 1))
        if value == b"\0":
            return bytes(result).decode("gbk")
        result.extend(value)
    raise AssertionError("unterminated original numeric text")


def native_flic_pixels(path, frame_count):
    """Actual original loader/decoder index planes, independent of the app."""
    raw, source_evidence = file_evidence(path)
    frame_total, width, height = struct.unpack_from("<HHH",raw,6)
    assert 0 < frame_count <= frame_total
    helper_path = ROOT / "tests/tools/original/export-original-battle-god-overlap.py"
    helper = module("final_draw_native_flic_loader", helper_path)
    vm = original.Uc(original.UC_ARCH_X86, original.UC_MODE_32)
    vm.mem_map(0x400000,(original.PE.OPTIONAL_HEADER.SizeOfImage+4095)&~4095)
    vm.mem_write(0x400000,PE_MEMORY)
    source_address,destination,stack=0x10000000,0x11000000,0x12000000
    for address in (source_address,destination,stack):
        vm.mem_map(address,0x200000)
    assert len(raw)<0x1ff000 and width*height<0x200000
    events=helper.native_load(vm,raw,source_address,stack)
    frames=[]
    for index in range(frame_count):
        sp=stack+0x1fff00
        vm.reg_write(UC_X86_REG_ESP,sp)
        vm.mem_write(sp,struct.pack("<5I",0x1000,source_address,destination,width,height))
        vm.emu_start(0x458030,0x1000,count=3000000)
        assert vm.reg_read(UC_X86_REG_EIP)==0x1000
        indices=bytes(vm.mem_read(destination,width*height))
        six_bit_palette=bytes(vm.mem_read(0x4e78d0,768))
        frames.append({"frame":index,"indicesSha256":digest(indices),"indicesHex":indices.hex(),
                       "paletteRgba":list(channel for n in range(256) for channel in [*(value<<2 for value in six_bit_palette[n*3:n*3+3]),255])})
    return {**source_evidence,"width":width,"height":height,"loader":"00457A80","decoder":"00458030",
            "loaderHelperPath":helper_path.relative_to(ROOT).as_posix(),"loaderHelperSha256":digest(helper_path.read_bytes()),
            "loaderFileEvents":events,"frames":frames}


class DrawObserver:
    def __init__(self, highlights):
        self.highlights = highlights
        self.frames = []
        self.current = None
        self.reverse = {}
        self.overlay_tick_calls = []
        self.overlay_reset_calls = []
        self.active_number = None
        self.machine_factory = original.machine
        self.original_ret = original.ret

    def numeric_ret(self, vm, *args, **kwargs):
        # Remove only the old wholesale numeric stub. The original CRT and
        # 45AB10 wrapper now run through the unchanged inert GDI boundaries.
        if vm.reg_read(UC_X86_REG_EIP) == 0x45ab10:
            return
        return self.original_ret(vm, *args, **kwargs)

    def machine(self):
        vm = self.machine_factory()
        for address in [0x4445f9, 0x45ab10, 0x45ab6c, 0x458c90, 0x458ba0, 0x458bf0, 0x458c50, 0x458c70, 0x30000000, 0x45a940,
                        0x458550, 0x4585c0, 0x4585a0, 0x456c20]:
            vm.hook_add(UC_HOOK_CODE, self.observe, begin=address, end=address)
        return vm

    def initialize_highlights(self, vm):
        pointers = set(HIGHLIGHTS)
        pointers.update(range(0x4e6418, 0x4e6428, 4))
        pointers.update(range(0x4e6728, 0x4e6738, 4))
        self.reverse = {original.u32(vm, pointer): pointer for pointer in sorted(pointers)}
        for pointer in HIGHLIGHTS:
            obj = original.u32(vm, pointer)
            meta = self.highlights[f"0x{pointer:08x}"]["constructorArguments"]
            for offset, value in [(0x0c, meta["x"]), (0x10, meta["y"]), (0x1c, 0), (0x20, 0),
                                  (0x24, meta["frameCount"]), (0x28, 0), (0x2c, 0), (0x30, 1), (0x34, meta["frameDurationMs"])]:
                original.w32(vm, obj + offset, value)

    def observe(self, vm, address, size, _):
        if address == 0x4445f9:
            if not self.frames:
                self.initialize_highlights(vm)
            self.current = {"index": len(self.frames), "draws": [], "highlightTickCalls": [], "highlightResetCalls": [],
                            "beforeCards": original.card_read(vm),
                            "beforePowers": [original.i16(vm, 0x4e6500), original.i16(vm, 0x4e6720)]}
            self.frames.append(self.current)
            return
        if self.current is None:
            return
        sp = vm.reg_read(UC_X86_REG_ESP)
        caller = original.u32(vm, sp)
        obj = vm.reg_read(UC_X86_REG_ECX)
        pointer = self.reverse.get(obj)
        common = {"order": len(self.current["draws"]), "helper": f"{address:08X}", "returnSite": f"{caller:08X}"}
        if address == 0x45ab10:
            assert caller in (0x44468f, 0x4446b5)
            self.active_number = {**common, "kind": "number", "x": original.i32(vm, sp+4),
                "y": original.i32(vm, sp+8), "color": original.u32(vm, sp+12), "value": original.i32(vm, sp+16),
                "fontRequests": [], "fontSelections": [], "deviceCalls": []}
            self.current["draws"].append(self.active_number)
        elif address == 0x45ab6c:
            assert self.active_number is not None
            assert self.active_number["fontRequests"] == self.active_number["fontSelections"] == []
            assert [call["helper"] for call in self.active_number["deviceCalls"]] == ["00458C50", "00458C90", "00458C70"]
            self.active_number = None
        elif self.active_number is not None and address in (0x458ba0, 0x458bf0, 0x458c50, 0x458c70):
            request = {"helper": f"{address:08X}", "returnSite": f"{caller:08X}"}
            if address == 0x458ba0:
                request.update(face=cstring(vm, original.u32(vm,sp+4)), width=original.i32(vm,sp+8),
                               height=original.i32(vm,sp+12), weight=original.i32(vm,sp+16))
                self.active_number["fontRequests"].append(request)
            elif address == 0x458bf0:
                self.active_number["fontSelections"].append(request)
            else:
                self.active_number["deviceCalls"].append(request)
        elif address == 0x458c90 and caller == 0x45ab61:
            draw = self.current["draws"][-1]
            assert draw["kind"] == "number"
            draw["text"] = cstring(vm, original.u32(vm, sp+16))
            draw["deviceCalls"].append({"helper": "00458C90", "returnSite": "0045AB61"})
            assert [original.i32(vm, sp+4), original.i32(vm, sp+8), original.u32(vm, sp+12)] == [draw["x"], draw["y"], draw["color"]]
            assert draw["text"] == str(draw["value"])
        elif address in (0x4585c0, 0x4585a0) and pointer in HIGHLIGHTS:
            record = {"pointer": f"0x{pointer:08x}", "helper": f"{address:08X}", "returnSite": f"{caller:08X}",
                      "orderBeforeNextDraw": len(self.current["draws"]), "frameBefore": original.i32(vm,obj+0x1c),
                      "lastTickBefore": original.u32(vm,obj+0x28), "firstBefore": bool(original.i32(vm,obj+0x30))}
            if address == 0x4585a0:
                record["requestedFrame"] = original.i32(vm, sp+4)
            self.current["highlightTickCalls" if address == 0x4585c0 else "highlightResetCalls"].append(record)
        elif address == 0x458550 and pointer in HIGHLIGHTS:
            meta = self.highlights[f"0x{pointer:08x}"]["constructorArguments"]
            selected = pointer >= 0x4e64b4
            slot = (pointer - (0x4e64b4 if selected else 0x4e64a0)) // 4
            self.current["draws"].append({**common, "kind": "selectedAnimation" if selected else "hoverAnimation",
                "pointer": f"0x{pointer:08x}", "slot": slot, "resource": meta["resource"],
                "x": original.i32(vm,obj+0x0c), "y": original.i32(vm,obj+0x10),
                "frame": original.i32(vm,obj+0x1c), "lastTick": original.u32(vm,obj+0x28),
                "first": bool(original.i32(vm,obj+0x30)), "firstPixelTransparent": meta.get("firstPixelTransparent", False)})
        elif address in (0x30000000, 0x45a940) and pointer is not None and pointer not in HIGHLIGHTS:
            selected = address == 0x30000000
            if selected:
                assert 0x4e6418 <= pointer < 0x4e6428 and caller == 0x443569
                kind = (pointer - 0x4e6418) // 4
                slot = vm.reg_read(UC_X86_REG_ESI)
                x, y = original.i32(vm, sp+4), original.i32(vm, sp+8)
                source_rect = None
            else:
                assert 0x4e6728 <= pointer < 0x4e6738
                kind = (pointer - 0x4e6728) // 4
                if caller == 0x443432:
                    slot = vm.reg_read(UC_X86_REG_EDI) & 0xffff
                elif caller == 0x4434e8:
                    slot = vm.reg_read(UC_X86_REG_ESI) // 3
                else:
                    assert caller == 0x4435ca, hex(caller)
                    slot = vm.reg_read(UC_X86_REG_ESI)
                x, y = original.i32(vm,obj+0x14), original.i32(vm,obj+0x18)
                assert original.i32(vm,obj+0x28) == 0
                source_rect = [0, 0, 55, 66]
            cards = original.card_read(vm)
            assert 0 <= slot < len(cards) and cards[slot]["kind"] == kind
            resource_address = (0x4960f0 if selected else 0x496128) + kind*4
            meta = original.RULES["resourcesByAddress"][f"0x{resource_address:08x}"]
            # Verify the table actually points to this source path in the PE.
            name_address = struct.unpack_from("<I", PE_MEMORY, resource_address-0x400000)[0]
            source_name = original.PE.get_string_at_rva(name_address-0x400000).decode("gbk")
            assert resource(source_name)["resource"] == meta["resource"]
            self.current["draws"].append({**common, "kind": "hand", "pointer": f"0x{pointer:08x}",
                "resourceAddress": f"0x{resource_address:08x}", "resource": meta["resource"],
                "slot": slot, "cardKind": kind, "selected": selected, "sourceSelectedFlag": cards[slot]["selected"],
                "x": x, "y": y, "sourceRect": source_rect, "transparentIndex": 1})
        elif address == 0x456c20:
            self.current["submitReturnSite"] = f"{caller:08X}"
            self.current["highlightTracks"] = {
                f"0x{pointer:08x}": {"frame": original.i32(vm,original.u32(vm,pointer)+0x1c),
                    "lastTick": original.u32(vm,original.u32(vm,pointer)+0x28),
                    "first": bool(original.i32(vm,original.u32(vm,pointer)+0x30))}
                for pointer in HIGHLIGHTS}

    def run(self, sequence, count):
        original.machine = self.machine
        original.ret = self.numeric_ret
        try:
            return original.sequence(sequence["seed"], count, sequence["initial"], sequence["strategy"], sequence["frames"][0]["elapsedMs"])
        finally:
            original.machine = self.machine_factory
            original.ret = self.original_ret


def export():
    baseline = json.loads(BASELINE.read_bytes())
    highlights = constructor_evidence()
    cases = []
    all_resources = {}
    for sequence_index, count in [(0, 150), (1, 150), (6, 100)]:
        sequence = baseline["sequences"][sequence_index]
        observer = DrawObserver(highlights)
        actual = observer.run(sequence, count)
        expected = sequence["frames"][:count]
        assert actual["frames"] == expected, (sequence_index, "complete old state or RNG changed")
        assert len(observer.frames) == count
        time = 0
        for index, (old, frame) in enumerate(zip(expected, observer.frames, strict=True)):
            time += old["elapsedMs"]
            frame.update(time=time, elapsedMs=old["elapsedMs"], action=old.get("action"), indexArg=old.get("index"),
                         rngState=old["after"]["rngState"], rngDraws=old["after"]["rngDraws"],
                         after={key: copy.deepcopy(old["after"][key]) for key in ["cards", "attack", "defense", "cardsMoving", "combatState"]})
            numbers = [draw for draw in frame["draws"] if draw["kind"] == "number"]
            assert len(numbers) == 2 and all("text" in draw for draw in numbers)
            assert [draw["value"] for draw in numbers] == frame["beforePowers"]
            assert [(draw["x"], draw["y"], draw["color"]) for draw in numbers] == [(403,440,255),(403,456,255)]
            frame["submittedPowers"] = [draw["value"] for draw in numbers]
            for draw in frame["draws"]:
                if "resource" in draw and draw["resource"] not in all_resources:
                    _, all_resources[draw["resource"]] = file_evidence(draw["resource"])
        cases.append({"sequenceIndex": sequence_index, "seed": sequence["seed"], "initial": sequence["initial"],
                      "strategy": sequence["strategy"], "executedPrefixLength": count,
                      "prefixSha256": digest(json.dumps(expected,separators=(",", ":")).encode()), "frames": observer.frames})
        print(f"Original final sequence {sequence_index}: {count} complete old frames/RNG unchanged; "
              f"{sum(len(frame['draws']) for frame in observer.frames)} actual scoped draw calls", flush=True)
    first = cases[0]["frames"]
    assert first[30]["submittedPowers"] == [0,0] and [first[30]["after"][key] for key in ("attack","defense")] == [304,186]
    assert not any(draw["kind"] == "hand" and draw["selected"] for draw in first[30]["draws"])
    assert len([draw for draw in first[31]["draws"] if draw["kind"] == "hand"]) == 5 and len(first[31]["after"]["cards"]) == 4
    assert len([draw for draw in first[0]["draws"] if draw["kind"] == "hand"]) == 1
    selected_pixels=native_flic_pixels("install/endfight/xtb.flc",2)
    background_path=original.RULES["resourcesByAddress"]["0x004961fc"]["resource"]
    background_pixels=native_flic_pixels(background_path,1)
    palette=background_pixels["frames"][0]["paletteRgba"]
    background_pixels["frames"][0].pop("indicesHex")
    for frame in selected_pixels["frames"]:
        frame.pop("paletteRgba")
    pixel_evidence={"selectedAnimation":selected_pixels,"backgroundFirstFrame":background_pixels,
                    "paletteRgba":palette,"paletteSha256":digest(bytes(palette)),
                    "method":"Independent scalar oracle uses actual original 00457A80/00458030 selected FLIC index planes, direct original 8-bit BMP rows, and the original background first-frame palette. It follows the actual scoped draw sequence. Glyph composition holds the approved WQY size-14 adaptation constant; this is not a default-DC font measurement.",
                    "limits":"This is a scoped draw-order/source-index experiment. BMP GDI construction remapping and unrelated final-battle palettes are not newly observed here; their historical full-screen pixels are not claimed."}
    return {"formatVersion": 1, "sourceSha256": PINS["source"], "baselinePath": BASELINE.relative_to(ROOT).as_posix(),
        "baselineSha256": PINS["baseline"], "recorderPath": RECORDER.relative_to(ROOT).as_posix(), "recorderSha256": PINS["recorder"],
        "constructorRecorderPath": CONSTRUCTOR.relative_to(ROOT).as_posix(), "constructorRecorderSha256": PINS["constructor"],
        "method": "Execute unchanged final-combat sequence prefixes; compare every old after field and RNG. Observe actual numeric helpers, bitmap/strip calls and independent selected/hover animation tick/reset/draw calls in submission order. Execute original 45AB10 and its integer-to-text CRT through inert GDI boundaries.",
        "constructorObjects": highlights, "resources": all_resources,"pixelEvidence":pixel_evidence,
        "orderEvidence": {"attackNumberCall": "0044468A", "defenseNumberCall": "004446B0", "handDrawAndInputCall": "004446C3",
            "recomputeCall": "004446D1", "acceptedAttackCompaction": "00444A25", "animationTick": "004585C0", "animationFrameReset": "004585A0",
            "constructorZeroFields": ["004583F7", "004583FA", "00458408", "0045840B", "0045840E"]},
        "verification": {"completeOldFramesMatched": sum(case["executedPrefixLength"] for case in cases),
            "drawCalls": sum(len(frame["draws"]) for case in cases for frame in case["frames"]),
            "numberCalls": sum(draw["kind"] == "number" for case in cases for frame in case["frames"] for draw in frame["draws"]),
            "handCalls": sum(draw["kind"] == "hand" for case in cases for frame in case["frames"] for draw in frame["draws"]),
            "selectedAnimationCalls": sum(draw["kind"] == "selectedAnimation" for case in cases for frame in case["frames"] for draw in frame["draws"])},
        "cases": cases,
        "limits": ["The baseline is the existing controlled combat-entry fixture; it is not a public full-life route or a historical OS screenshot.",
            "The old generic 10-frame/71-ms highlight device objects are replaced only by freshly captured original constructor/FLC-header metadata; every old observable gameplay, animation, sound and RNG field must remain exactly equal.",
            "The original 4585C0 tick and 4585A0 frame-reset code execute. 458610 pixel decode/upload is the existing inert device boundary; no historical FLIC surface output is claimed by this call recorder.",
            "Old input sequences never hover: hover constructors and retained tracks are verified, while hover-hit rendering remains outside these input paths.",
            "All 800 original numeric helper executions call GetDC, the TextOut wrapper and ReleaseDC without any font-creation request or font selection. The helper's inherited/default DC font cannot be inferred from the application's current size 14, from a damage-text font on another DC acquisition, or from a modern Windows default.",
            "GDI glyph rasterization and inherited font metrics are isolated; numeric value, actual formatted text, COLORREF and coordinates are observed. Pixel comparisons may hold the existing WQY size-14 adaptation constant as an explicit environment condition; they cannot establish historical default-DC font size or glyphs.",
            "Existing HUD pixel loops and unrelated bitmap/image calls retain their prior isolation; scoped draw order refers only to numeric, hand and highlight submissions."]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    result = export()
    encoded = json.dumps(result, ensure_ascii=False, separators=(",", ":")).encode() + b"\n"
    if args.check:
        assert OUTPUT.read_bytes() == encoded, "fresh final-battle draw observations differ from frozen fixture"
    else:
        OUTPUT.write_bytes(encoded)
    print(json.dumps({"verified": True, "check": args.check, "sha256": digest(encoded), **result["verification"]}))
