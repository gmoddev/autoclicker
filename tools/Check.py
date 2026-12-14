"""Offline checks with native tests confined to a private desktop."""
import argparse
import json
import os
import pathlib
import subprocess
import sys


def Main():
    Parser = argparse.ArgumentParser()
    Parser.add_argument('--personal-data', type=pathlib.Path, help='Opt-in read-only recording validation')
    Args = Parser.parse_args()
    Root = pathlib.Path(__file__).resolve().parents[1]
    Out = Root / 'artifacts'
    Out.mkdir(exist_ok=True)
    Env = os.environ.copy()
    Target = pathlib.Path(Env.get('CARGO_TARGET_DIR', Root / 'target')).resolve()
    Env['CARGO_TARGET_DIR'] = str(Target)
    Cargo = [str(pathlib.Path.home() / '.cargo/bin/cargo.exe'), '+1.98.0']
    Results = []

    def Run(Name, Command, Timeout=120):
        Log = Out / f'{Name}.log'
        with Log.open('wb') as File:
            Result = subprocess.run(Command, cwd=Root, env=Env, stdout=File,
                                    stderr=subprocess.STDOUT, timeout=Timeout,
                                    creationflags=subprocess.CREATE_NO_WINDOW)
        Results.append({'Stage': Name, 'ExitCode': Result.returncode, 'Log': Log.name})
        print(f'[PulseClick:Check] {Name}: {Result.returncode}', flush=True)
        if Result.returncode:
            raise RuntimeError(f'{Name} failed. See {Log}')
        return Log

    def Isolated(Name, Command):
        Run(Name, [sys.executable, 'tools/Isolated.py', '--cwd', '.', '--timeout', '90',
                   '--log', f'artifacts/{Name}-child.log', '--'] + Command)

    try:
        Run('Format', Cargo + ['fmt', '--', '--check'])
        Log = Run('CompileTests', Cargo + ['test', '--locked', '--offline', '-j1', '--no-run', '--message-format=json'])
        Images = []
        for Line in Log.read_text(encoding='utf-8', errors='replace').splitlines():
            try:
                Record = json.loads(Line)
            except json.JSONDecodeError:
                continue
            if Record.get('reason') == 'compiler-artifact' and Record.get('profile', {}).get('test') and Record.get('executable'):
                Images.append(Record['executable'])
        if len(Images) != 1:
            raise RuntimeError('Expected one native test executable')
        Isolated('Tests', [Images[0], '--test-threads=1', '--nocapture'])
        if Args.personal_data:
            Env['PULSECLICK_RHYTHM_DATA'] = str(Args.personal_data.resolve())
            Isolated('PersonalData', [Images[0], 'personal::Tests::LocalRecordingAtTwentyCps', '--exact', '--ignored', '--nocapture', '--test-threads=1'])
        # Existing lint categories in lifecycle, native ABI bindings and older tests.
        # Keep other warnings denied, without broadening this feature into a cleanup.
        Baseline = ['manual_find', 'needless_borrows_for_generic_args', 'needless_borrow',
                    'upper_case_acronyms', 'manual_dangling_ptr', 'never_loop',
                    'too_many_arguments', 'field_reassign_with_default', 'cloned_ref_to_slice_refs']
        Flags = [Flag for Name in Baseline for Flag in ['-A', f'clippy::{Name}']]
        Run('Clippy', Cargo + ['clippy', '--locked', '--offline', '--all-targets', '-j1', '--', '-D', 'warnings'] + Flags)
        Run('Release', Cargo + ['build', '--locked', '--offline', '--release', '-j1'])
    finally:
        (Out / 'Checks.json').write_text(json.dumps({'Results': Results}, indent=2), encoding='utf-8')


if __name__ == '__main__':
    Main()
