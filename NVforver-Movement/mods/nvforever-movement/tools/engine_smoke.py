"""Run a movement scenario in an isolated NVForever home, never an existing save."""
import argparse
import json
import math
import os
from pathlib import Path
import re
import subprocess


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--engine-dir', type=Path, required=True)
    p.add_argument('--engine-binary', type=Path)
    p.add_argument('--mod', type=Path, help='explicit development component folder')
    p.add_argument('--package', type=Path, help='test discovery from an extracted manager ZIP instead of --codemod')
    p.add_argument('--native-package', type=Path, help='test a root-manifest ZIP through isolated home/codemods discovery')
    p.add_argument('--data', type=Path, required=True)
    p.add_argument('--out', type=Path, required=True)
    p.add_argument('--scenario', type=Path, required=True)
    a = p.parse_args()
    if not any(os.environ.get(k) for k in ('WAYLAND_DISPLAY', 'WAYLAND_SOCKET', 'DISPLAY')):
        p.error('a live graphical session is required; set its DISPLAY or WAYLAND_DISPLAY before launching')
    scenario = json.loads(a.scenario.read_text())
    seconds = float(scenario.get('seconds', 24))
    capture = float(scenario.get('capture', seconds - 2))
    if not (math.isfinite(seconds) and 5 <= seconds <= 90 and 0 < capture < seconds):
        p.error('scenario timing must be finite, 5 <= seconds <= 90 and 0 < capture < seconds')
    engine_dir = a.engine_dir.resolve()
    binary = (a.engine_binary or engine_dir / 'nvforever').resolve()
    data = a.data.resolve()
    if not binary.is_file() or not data.is_dir():
        p.error('engine executable and Data directory must exist')
    out = a.out.resolve()
    if out.exists():
        p.error('use a new output directory; existing evidence must not be overwritten')
    out.mkdir(parents=True)
    (out / 'home').mkdir()
    env = {k: v for k, v in os.environ.items() if not k.startswith('NVF_PLAY_TEST_')}
    env.update(NVFOREVER_HOME=str(out / 'home'), XDG_CACHE_HOME=str(out / 'cache'), NVF_REPORTS='0')
    for key, value in scenario.get('env', {}).items():
        if not key.startswith('NVF_PLAY_TEST_') or not isinstance(value, str):
            p.error('scenario environment accepts only string NVF_PLAY_TEST_* values')
        env[key] = value.replace('{out}', str(out))
    if a.mod and (a.package or a.native_package) or a.package and a.native_package:
        p.error('choose only one of --mod, --package, or --native-package')
    mod = (a.mod or Path(__file__).resolve().parents[1]).resolve()
    load_args = ['--no-mod-layers', '--codemod', str(mod)]
    if a.package or a.native_package:
        import tomllib
        import zipfile
        layer = out / 'home/codemods/nvforever-movement' if a.native_package else out / 'installed-mod'
        with zipfile.ZipFile((a.native_package or a.package).resolve()) as z:
            names = z.namelist()
            if z.testzip() or len(names) != len(set(names)) or any(Path(n).is_absolute() or '..' in Path(n).parts for n in names):
                p.error('invalid package integrity or paths')
            z.extractall(layer)
        manifests = [layer / 'codemod.toml'] if a.native_package else list(layer.glob('NVForever/CodeMods/*/codemod.toml'))
        if len(manifests) != 1 or not manifests[0].is_file():
            p.error('package must contain one code mod in the selected layout')
        manifest = tomllib.loads(manifests[0].read_text())
        identity = manifest['id']
        if identity != 'nvforever-movement':
            p.error('expected the nvforever-movement package')
        permissions = ', '.join(sorted(manifest['permissions']))
        (out / 'home' / 'codemods.ini').write_text(f'[CodeMods]\n{identity}=1\n[CodeModPermissions]\n{identity}={permissions}\n')
        load_args = ['--no-mod-layers'] if a.native_package else ['--mod-layer', str(layer)]
    initial_config = scenario.get('config', {})
    if initial_config:
        if any(not isinstance(k, str) or not k.replace('_', '').isalnum() or isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value) for k, value in initial_config.items()):
            p.error('fixture config requires simple keys and finite numbers')
        with (out / 'home' / 'codemods.ini').open('a') as f:
            f.write('\n[nvforever-movement]\n' + ''.join(f'{k}={value}\n' for k, value in initial_config.items()))
    (out / 'home' / 'NVForever.ini').write_text('[Game]\nsneak-bounding-box=1\n')
    screenshot = out / 'result.png'
    # The stock engine adds readiness-held seconds to its run limit itself.
    runtime_seconds = seconds
    # Use the test-aid shutter: the CLI --screenshot option exits the game early.
    shots = env.get('NVF_PLAY_TEST_SHOTS', '')
    env['NVF_PLAY_TEST_SHOTS'] = (shots + ',' if shots else '') + f'{capture}:{screenshot}'
    command = [str(binary), '--data', str(data), '--plugins', 'FalloutNV.esm',
               *load_args, '--play', '--cell', 'Goodsprings', '--physics-hz', '60',
               '--no-npc-packages', '--no-messages', '--hour', '12',
               '--pos=' + scenario.get('position', '-67640,3334,8392'),
               '--heading', str(scenario.get('heading', 270)), '--pitch', str(scenario.get('pitch', 0)), '--run-seconds', str(runtime_seconds),
               '--size', '960x600', '--no-music', '--no-sound', '--no-voice',
               '--radius', '1', '--no-lod', '--no-grass']
    if scenario.get('first_person_body', False):
        command.append('--first-person-body')
    (out / 'invocation.json').write_text(json.dumps({'command': command,
        'scenario': scenario, 'engine_dir': str(engine_dir)}, indent=2) + '\n')
    with (out / 'runtime.log').open('w') as log:
        try:
            result = subprocess.run(command, cwd=engine_dir, env=env,
                                    stdout=log, stderr=subprocess.STDOUT, timeout=180)
        except subprocess.TimeoutExpired:
            print('FAIL: engine exceeded 180 seconds; child terminated')
            return 1
    text = re.sub(r'\x1b\[[0-9;]*m', '', (out / 'runtime.log').read_text(errors='replace'))
    missing = [x for x in scenario.get('require', []) if x not in text]
    forbidden = ['panicked at', 'motion tier restart', 'motion tier stopped:',
                 'motion tier started again', 'motion init failed'] + scenario.get('forbid', [])
    errors = [x for x in forbidden if x in text]
    for line in text.splitlines():
        if 'VM actual frame=' in line or ('VM frame=' in line and 'event= pos=' in line):
            continue  # Full-rate feedback remains in runtime.log; show transitions here.
        if any(x in line for x in ('codemod[', 'console:', 'test aid:', 'panicked')):
            print(line[:900])
    summary = {'exit_code': result.returncode, 'screenshot': screenshot.is_file(),
               'missing': missing, 'errors': errors}
    (out / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
    print(json.dumps(summary))
    print('Evidence:', out)
    return int(bool(result.returncode or missing or errors or not screenshot.is_file()))


if __name__ == '__main__':
    raise SystemExit(main())
