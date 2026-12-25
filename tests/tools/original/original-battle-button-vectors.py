"""Execute the original ordinary-battle button visibility and attack guards."""
import hashlib
import importlib.util
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
spec = importlib.util.spec_from_file_location("battle_vectors", ROOT / "tests/tools/original/original-battle-vectors.py")
battle = importlib.util.module_from_spec(spec)
spec.loader.exec_module(battle)


def run(name, **changes):
    state = dict(phase="playing", playerCooldown=2, playerTenths=30, playerSeconds=3,
                 selected=[True, False, False, False, False], playerAttacking=False,
                 enemyAttacking=False, dealing=False, resultStarted=False, won=False, lost=False)
    state.update(changes)
    machine = battle.Machine(42, battle.before(), battle.persistent())
    vm = machine.vm
    fields = {
        "playerCooldown": (0x4ba77c, 2), "playerTenths": (0x4ba3e4, 2),
        "playerSeconds": (0x4ba448, 2), "playerAttacking": (0x4ba778, 4),
        "enemyAttacking": (0x4ba750, 4), "dealing": (0x4ba59c, 4),
        "won": (0x4ba64c, 4), "lost": (0x4ba6c4, 4),
    }
    for field, (address, width) in fields.items():
        battle.put(vm, address, state[field], width)
    battle.put(vm, 0x4ba7c8, any(state["selected"]))
    battle.put(vm, 0x4ba6d0, 0x20010000)
    battle.put(vm, 0x2001001c, 0)
    vm.reg_write(battle.UC_X86_REG_EBX, 0)
    vm.reg_write(battle.UC_X86_REG_ESI, int(state["resultStarted"]))
    result = dict(name=name, state=state, buttonVisible=False, attackAccepted=False)

    def hook(vm, address, size, user):
        if address == 0x45a090:
            # This UI routine draws its button and records a release. Retain
            # the original caller's separate guards after that device action.
            result["buttonVisible"] = True
            battle.put(vm, 0x2001001c, 1)
            machine.ret(args=4)
        elif address in (0x433f52, 0x434186):
            result["attackAccepted"] = address == 0x433f52
            vm.reg_write(battle.UC_X86_REG_EIP, battle.STOP)

    vm.hook_add(battle.UC_HOOK_CODE, hook)
    machine.call(0x433e9b)
    return result


if __name__ == "__main__":
    cases = [
        run("ready-selected"),
        run("ready-unselected", selected=[False] * 5),
        run("enemy-attacking", enemyAttacking=True),
        run("enemy-attacking-unselected", enemyAttacking=True, selected=[False] * 5),
        run("tenths-before-boundary", playerTenths=29),
        run("seconds-before-boundary", playerSeconds=1),
        run("zero-cooldown-ready", playerCooldown=0, playerTenths=10, playerSeconds=0),
        run("dealing", dealing=True),
        run("player-attacking", playerAttacking=True),
        run("result-started", resultStarted=True),
        run("won", won=True),
        run("lost", lost=True),
    ]
    result = {
        "sourceSha256": hashlib.sha256(battle.SOURCE.read_bytes()).hexdigest(),
        "method": "Original x86 0x433e9b..0x433f52/0x434186; 0x45a090 is the only stub, recording button draw and an in-bounds release.",
        "cases": cases,
    }
    target = ROOT / "tests/fixtures/original-battle-button.json"
    target.write_text(json.dumps(result, indent=2) + "\n", encoding="utf8")
    print(f"{len(cases)} original battle button cases -> {target.relative_to(ROOT)}")
