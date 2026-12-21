"""Exercise one known NPC in an isolated NVForever home; never load a user save."""
import argparse
import os
from pathlib import Path
import re
import subprocess


def phase_trace_errors(text, required, lethal=False):
    phases = re.findall(r"\bphase=(Balancing|Reacting|Falling|Settled|Recovering|Dead|Suspended)\b", text)
    remaining = list(required)
    fatal = ("Agent disabled for", "Agent refused rig", "Delirium controller disabled for", "Delirium Agent refused rig", "Original controller disabled for", "Original controller refused rig",
             "motion init failed", "motion tier restart", "motion tier stopped:", "motion tier started again", "panicked at")
    errors = ["fatal runtime marker: " + marker for marker in fatal if marker in text]
    dead = False
    for phase in phases:
        if phase == "Dead":
            dead = True
        if dead and phase == "Recovering":
            errors.append("dead actor entered recovery")
        if remaining and phase == remaining[0]:
            remaining.pop(0)
    if lethal:
        if not re.search(r"GetDead on [^\r\n]* >> 1(?:\.0+)?(?:\s|$)", text):
            errors.append("GetDead did not confirm the tested actor's death")
        if "native death handoff:" not in text:
            errors.append("native corpse handoff was not observed")
    if remaining:
        errors.append("missing ordered phase suffix: " + ", ".join(remaining))
    return errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-dir", type=Path, required=True, help="Engine working/resource directory")
    parser.add_argument("--engine-binary", type=Path, help="Explicit isolated engine executable; default: engine-dir/nvforever")
    parser.add_argument("--data", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--actor", required=True, help="Placed humanoid reference from the tested game's records")
    parser.add_argument("--second-actor", help="Second verified placed NPC for automatic multi-actor discovery fixture")
    parser.add_argument("--normal-package", action="store_true", help="Use an owned normal mod layer and explicit enabled permissions, not --codemod")
    parser.add_argument("--normal-home", action="store_true", help="Use isolated home/codemods, no --codemod or mod layer")
    parser.add_argument("--position", required=True)
    parser.add_argument("--heading", default="270")
    parser.add_argument("--capture-at", type=float, default=19.0)
    parser.add_argument("--detach-at", type=float, default=15.0)
    parser.add_argument("--initial-only", action="store_true", help="Capture during calibration; do not require later teardown markers")
    parser.add_argument("--repeat-attach", action="store_true", help="Detach and reattach the same living NPC; require a fresh Agent and clean second release")
    parser.add_argument("--lethal", action="store_true", help="Set test NPC health to five before firing; require terminal Dead phase")
    parser.add_argument("--live-shot", action="store_true", help="Fire the verified base-game 10mm pistol at the selected NPC after calibration")
    parser.add_argument("--require-phase", action="append", default=[],
                        choices=["Balancing", "Reacting", "Falling", "Settled", "Recovering", "Dead", "Suspended"],
                        help="Require phase transitions in the given order; repeat for the full lifecycle")
    args = parser.parse_args()
    if args.second_actor and (not re.fullmatch(r"[0-9A-Fa-f]{8}", args.second_actor)
        or args.second_actor.lower() == args.actor.lower() or args.repeat_attach or args.lethal or args.initial_only):
        parser.error("second actor must be a distinct eight-digit living NPC; no repeat/lethal/initial fixture")
    final_detach = args.detach_at + 5.0 if args.repeat_attach else args.detach_at
    if args.repeat_attach and (args.lethal or args.initial_only or args.capture_at < final_detach):
        parser.error("--repeat-attach needs a living full smoke captured after its second detach")
    if args.lethal and not args.live_shot:
        parser.error("--lethal requires --live-shot")
    if args.live_shot and (args.initial_only or args.capture_at < args.detach_at):
        parser.error("--live-shot requires a full smoke with capture at or after detach")
    if not args.capture_at > 0 or not args.capture_at < 90:
        parser.error("--capture-at must be finite and in (0, 90)")
    if not re.fullmatch(r"[0-9A-Fa-f]{8}", args.actor):
        parser.error("--actor must be eight hexadecimal digits")
    args.engine_dir = args.engine_dir.resolve()
    args.data = args.data.resolve()
    args.out = args.out.resolve()
    binary = (args.engine_binary or args.engine_dir / "nvforever").resolve()
    if not binary.is_file():
        parser.error("engine executable does not exist")
    if not args.engine_dir.is_dir() or not args.data.is_dir():
        parser.error("engine working directory or game data directory does not exist")
    version = Path(__file__).resolve().parents[1]
    args.out.mkdir(parents=True, exist_ok=True)
    home = args.out / "home"
    home.mkdir(exist_ok=True)
    env = dict(os.environ, NVFOREVER_HOME=str(home), XDG_CACHE_HOME=str(args.out / "cache"), NVF_REPORTS="0")
    env["NVF_PLAY_TEST_CONSOLE"] = (
        f"1:DV_Auto 0;1.2:close;5:prid {args.actor};5.2:moveto player -200 0 0;5.4:tai;5.6:close;"
        f"8:prid {args.actor};8.2:DV_Attach;8.5:close;"
        f"12:DV_Status;12.2:close;{args.detach_at}:DV_Detach;{args.detach_at + 0.2}:close"
    )
    if args.lethal:
        env["NVF_PLAY_TEST_CONSOLE"] = (
            env["NVF_PLAY_TEST_CONSOLE"]
            + f";6:prid {args.actor};6.2:setav Health 5;6.4:close"
            + f";14:prid {args.actor};14.2:getdead;14.4:close"
        )
    if args.repeat_attach:
        env["NVF_PLAY_TEST_CONSOLE"] += (
            f";{args.detach_at+1.0}:prid {args.actor};{args.detach_at+1.2}:DV_Attach;{args.detach_at+1.4}:close"
            f";{final_detach}:DV_Detach;{final_detach+0.2}:close"
        )
    if args.second_actor:
        env["NVF_PLAY_TEST_CONSOLE"] = (
            f"1:DV_Auto 0;1.2:close;5:prid {args.actor};5.2:moveto player -200 -90 0;"
            f"5.4:prid {args.second_actor};5.6:moveto player -200 90 0;5.8:tai;6:close;"
            f"8:DV_Auto 1;8.2:close;12:DV_Status;12.2:close;"
            f"{args.detach_at}:DV_Auto 0;{args.detach_at+0.2}:close"
        )
    env["NVF_PLAY_TEST_CONSOLE"] = ";".join(sorted(
        env["NVF_PLAY_TEST_CONSOLE"].split(";"), key=lambda item: float(item.partition(":")[0])))
    if args.live_shot:
        # IDs verified with the installed fnvtool against FalloutNV.esm.
        env["NVF_PLAY_TEST_GIVE"] = "00004241:24"
        env["NVF_PLAY_TEST_EQUIP"] = "0000434F"
        env["NVF_PLAY_TEST_NO_SPREAD"] = "1"
        env["NVF_PLAY_TEST_CONTROL"] = (
            f"6.5:weapon,10.2:aimnpc=0.65:{args.actor},10.4:fire,10.5:fire"
        )
        if args.second_actor:
            env["NVF_PLAY_TEST_CONTROL"] += f",11.2:aimnpc=0.65:{args.second_actor},11.4:fire,11.5:fire"
    screenshot = args.out / "reaction.png"
    if screenshot.exists():
        parser.error("output already contains a screenshot; use a fresh output directory")
    load_args=["--no-mod-layers","--codemod",str(version)]
    if args.normal_package or args.normal_home:
        import shutil, tomllib
        manifest=tomllib.loads((version/"codemod.toml").read_text())
        layer=args.out/"installed-mod"
        package=(home/"codemods"/manifest["id"]) if args.normal_home else (layer/"NVForever"/"CodeMods"/manifest["id"])
        package.mkdir(parents=True)
        for name in ["codemod.toml",manifest["component"],"LICENSE"]:
            shutil.copyfile(version/name,package/name)
        permissions=", ".join(sorted(manifest["permissions"]))
        (home/"codemods.ini").write_text(f'[CodeMods]\n{manifest["id"]}=1\n[CodeModPermissions]\n{manifest["id"]}={permissions}\n')
        load_args=["--no-mod-layers"] if args.normal_home else ["--mod-layer",str(layer)]
    command = [str(binary), "--data", str(args.data),
               "--plugins", "FalloutNV.esm", *load_args,
               "--play", "--pos=" + args.position, "--heading", args.heading,
               "--run-seconds", str(max(30.0,args.capture_at + 5.0,final_detach + 5.0)), "--screenshot", str(screenshot),
               "--screenshot-delay", str(args.capture_at), "--size", "960x600", "--no-music", "--no-sound",
               "--no-voice", "--radius", "1", "--no-lod", "--no-grass"]
    log_path = args.out / "runtime.log"
    with log_path.open("w") as log:
        try:
            result = subprocess.run(command, cwd=args.engine_dir, env=env, stdout=log,
                                    stderr=subprocess.STDOUT, timeout=100)
        except subprocess.TimeoutExpired:
            print("FAIL: isolated engine smoke exceeded 100 seconds; child terminated")
            return 1
    text = re.sub(r"\x1b\[[0-9;]*m", "", log_path.read_text(errors="replace"))
    for line in text.splitlines():
        if "codemod[" in line or "console:" in line or "panicked" in line:
            print(line[:600])
    expected = ["Delirium Agent bridge ready", "attached NPC", "installed get-up clips loaded",
                "Delirium Agent initialized", "released NPC"]
    if args.initial_only:
        expected = expected[:4]
    if args.live_shot:
        expected.append(f"hit reaction on {args.actor.upper()}")
    if args.lethal:
        expected.extend(["phase=Dead", "native death handoff:"])
    missing = [marker for marker in expected if marker not in text]
    actor_trace = "\n".join(line for line in text.splitlines()
        if "phase=" not in line or f"actor={args.actor.upper()}" in line)
    trace_errors = phase_trace_errors(actor_trace, args.require_phase, lethal=args.lethal)
    if args.live_shot:
        required_actors=[args.actor.upper()]+([args.second_actor.upper()] if args.second_actor else [])
        motor_actors={a for a,n in re.findall(r"stock motor targets queued: actor=([0-9A-F]{8}) count=(\d+)",text) if int(n)>0}
        for actor in required_actors:
            if actor not in motor_actors: trace_errors.append("no nonempty stock motor targets queued for "+actor)
    if args.second_actor:
        for actor in [args.actor.upper(),args.second_actor.upper()]:
            for marker in [f"attached NPC {actor}",f"Delirium Agent initialized for {actor}",f"released NPC {actor}"]:
                if marker not in text: trace_errors.append("missing multi-actor marker: "+marker)
            if args.live_shot and f"hit reaction on {actor}" not in text:
                trace_errors.append("missing actual hit on "+actor)
        if "owned=2" not in text: trace_errors.append("two concurrent owned NPCs were not observed")
    if args.repeat_attach:
        if text.count("Delirium Agent initialized") < 2:
            trace_errors.append("reattachment did not initialize a fresh original controller")
        if text.count("released NPC") < 2:
            trace_errors.append("both explicit detachments did not release resources")
    print("engine exit:", result.returncode, "screenshot:", screenshot.is_file(), "missing markers:", missing)
    print("phase trace errors:", trace_errors)
    print("log:", log_path)
    if result.returncode or missing or trace_errors or not screenshot.is_file():
        if result.returncode:
            print("\n".join(text.splitlines()[-12:]))
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
