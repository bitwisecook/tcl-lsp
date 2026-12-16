#!/usr/bin/env python3
import argparse
import csv
import os
import shlex
import shutil
import subprocess
import tempfile
from pathlib import Path


BUNDLE = Path(__file__).resolve().parent
PINS = {'8.4': '8.4.20', '8.5': '8.5.19', '8.6': '8.6.18', '9.0': '9.0.5', '9.1': '9.1.0'}
IMPORTS = ('wildcard', 'test_glob', 'exact_cleanup', 'exact_bytestring', 'exact_iterations')
PREFIX = '::tcltest::'


def shell_for(release):
    name = f'tclsh{release}'
    setting = os.environ.get('TCL_LSP_TCL_BIN_DIR')
    if setting:
        shell = Path(setting).expanduser().resolve() / name
        if os.access(shell, os.X_OK) and shell.is_file():
            return shell
    command = shutil.which(name)
    if command:
        return Path(command).absolute()
    raise FileNotFoundError(f'cannot find {name}; set TCL_LSP_TCL_BIN_DIR')


def run(shell, directory):
    env = os.environ.copy()
    env.pop('TCL_LIBRARY', None)
    env.pop('TCLLIBPATH', None)
    env['LC_ALL'] = 'C'
    command = [str(shell), str(BUNDLE / 'probe.tcl')]
    process = subprocess.run(command, cwd=directory, env=env, capture_output=True,
                             timeout=10, check=False)
    invoked = shlex.join(['env', '-u', 'TCL_LIBRARY', '-u', 'TCLLIBPATH', 'LC_ALL=C', *command])
    (directory / 'probe.command').write_text(
        f'cd {shlex.quote(str(directory))}\n{invoked}\nexit_status={process.returncode}\n'
    )
    (directory / 'probe.stdout').write_bytes(process.stdout)
    (directory / 'probe.stderr').write_bytes(process.stderr)
    if process.returncode or process.stderr:
        raise RuntimeError(f'{shell}: inspect {directory / "probe.stderr"}')
    return {name: fields for name, *fields in
            (line.split('\t') for line in process.stdout.decode().splitlines())}


def destination(parser, provided):
    if provided is None:
        return Path(tempfile.mkdtemp(prefix='tcl-lsp-3012-native-')).resolve()
    directory = provided.resolve()
    if directory.exists() and (not directory.is_dir() or any(directory.iterdir())):
        parser.error('--output-dir must be new or an empty directory')
    directory.mkdir(parents=True, exist_ok=True)
    return directory


def validate(data, pin):
    if data['patchlevel'] != [pin]:
        raise ValueError(f'expected Tcl {pin}, got {data["patchlevel"]}')
    patterns = set(data['patterns'][0].split())
    effective = data['effective'][0].split()
    qualified = set(data['commands'][0].split())
    if patterns != set(effective):
        raise ValueError(f'{pin}: the export pattern list differs from effective exports')
    if data['wildcard'][0:2] != ['0', ' '.join(PREFIX + name for name in effective)]:
        raise ValueError(f'{pin}: Tcl wildcard import differs from effective exports')
    if data['test_glob'][0:2] != ['0', f'{PREFIX}test {PREFIX}testConstraint {PREFIX}testsDirectory']:
        raise ValueError(f'{pin}: unexpected test* import')
    expect_bytestring = pin.startswith('8.')
    if ('bytestring' in patterns) != expect_bytestring or (PREFIX + 'bytestring' in qualified) != expect_bytestring:
        raise ValueError(f'{pin}: unexpected bytestring availability')
    byte_alias = PREFIX + 'bytestring' if expect_bytestring else ''
    if data['exact_bytestring'][:2] != ['0', byte_alias]:
        raise ValueError(f'{pin}: unexpected exact bytestring import')
    if data['exact_cleanup'][:2] != ['0', PREFIX + 'cleanupTests']:
        raise ValueError(f'{pin}: unexpected exact cleanupTests import')
    if data['exact_iterations'][:2] != ['0', '']:
        raise ValueError(f'{pin}: unexpected exact testIterations import')


def main():
    parser = argparse.ArgumentParser(description='Probe the namespace exports of the pinned tcltest packages.')
    parser.add_argument('--output-dir', type=Path, help='new or empty directory for results and transcripts')
    args = parser.parse_args()
    directory = destination(parser, args.output_dir)
    with (directory / 'results.tsv').open('w', newline='') as stream:
        rows = csv.writer(stream, delimiter='\t', lineterminator='\n')
        rows.writerow(('patchlevel', 'package', 'patterns_count', 'commands_count', 'effective_count',
                       'qualified_testIterations', 'authored_order_patterns', 'qualified_commands',
                       'effective_exports', *IMPORTS))
        for release, pin in PINS.items():
            patch_dir = directory / pin
            patch_dir.mkdir()
            try:
                data = run(shell_for(release), patch_dir)
                validate(data, pin)
            except (OSError, RuntimeError, ValueError) as error:
                parser.error(str(error))
            patterns = data['patterns'][0]
            commands = data['commands'][0]
            effective = data['effective'][0]
            rows.writerow((pin, data['package'][0], len(patterns.split()), len(commands.split()),
                           len(effective.split()), PREFIX + 'testIterations' in commands.split(),
                           patterns, commands, effective,
                           *(data[name][1] or "∅" for name in IMPORTS)))
    print(directory / 'results.tsv')


if __name__ == '__main__':
    main()
