"""replay.py VM OUT ISSUE...: run each repro program of the issues on every pinned release and compare with tclsh."""
import json, pathlib, re, subprocess, sys
vm, out, *issues = sys.argv[1:]
out = pathlib.Path(out); out.mkdir(parents=True, exist_ok=True)
rows = bad = 0
lines = []
for n in issues:
    body = json.loads(subprocess.check_output(['gh', 'api', f'repos/bitwisecook/tcl-lsp/issues/{n}']))['body'].replace('\r', '')
    for i, src in enumerate(re.findall(r'^```tcl\n(.*?)^```', body, re.S | re.M), 1):
        f = out / f'{n}-{i}.tcl'; f.write_text(src)
        for v in '8.4 8.5 8.6 9.0 9.1'.split():
            run = lambda c: subprocess.run(c, capture_output=True, timeout=60, cwd=out, stdin=subprocess.DEVNULL)
            a = run([f'tclsh{v}', f.name]); b = run([vm, '--tcl-version', v, f.name])
            same = a.stdout == b.stdout and (a.returncode == 0) == (b.returncode == 0)
            rows += 1; bad += not same
            lines.append(f'{f.name} {v} {"match" if same else "DIFF"} {a.stdout.decode()!r}' + ('' if same else f' tclvm {b.stdout.decode()!r}'))
lines.append(f'{rows} runs, {bad} differ')
(out / 'issue-programs.txt').write_text('\n'.join(lines) + '\n')
print('\n'.join(l for l in lines if 'DIFF' in l)); print(lines[-1])
