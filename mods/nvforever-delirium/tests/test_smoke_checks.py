"""Checks the smoke verifier itself; this is not a game-runtime test."""
from smoke_runtime import phase_trace_errors


def test_phase_trace():
    required = ["Balancing", "Reacting", "Falling", "Settled", "Recovering", "Balancing"]
    valid = "\n".join("phase=" + phase for phase in required)
    assert not phase_trace_errors(valid, required)
    assert phase_trace_errors(valid.replace("phase=Falling", "phase=Reacting"), required)
    assert phase_trace_errors("phase=Recovering phase=Settled", ["Settled", "Recovering"])
    assert phase_trace_errors("phase=Dead phase=Suspended phase=Recovering", [])
    assert not phase_trace_errors("phase=Reacting phase=Dead", ["Reacting", "Dead"])
    assert phase_trace_errors("", ["Balancing"])
    assert phase_trace_errors("phase=Falling Agent disabled for 00104C80", ["Falling"])
    assert phase_trace_errors("phase=Reacting Original controller disabled for 00104C80", ["Reacting"])
    assert phase_trace_errors("phase=Reacting motion tier stopped: interrupt", ["Reacting"])
    assert phase_trace_errors("phase=Dead\nGetDead on NPC >> 0.00\nDV_Attach >> 1.00", ["Dead"], lethal=True)
    assert not phase_trace_errors("phase=Dead\nnative death handoff: actor=123\nGetDead on NPC >> 1.00\n", ["Dead"], lethal=True)
    assert phase_trace_errors("phase=Dead\nnative death handoff: actor=123\nGetDead on NPC >> 10.00\n", ["Dead"], lethal=True)
    print("Smoke trace verifier passed, including exact death query and corpse handoff; not an engine behavior result.")


if __name__ == "__main__":
    test_phase_trace()
