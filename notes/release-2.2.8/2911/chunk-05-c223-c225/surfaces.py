"""Compare the CLI and the settled LSP server with real Tcl on fixtures.
Usage: surfaces.py CHECKOUT TCLSH_DIR OUT.tsv FIXTURE..."""
import concurrent.futures as f, json, os, shutil, subprocess, sys, tempfile
root, shells, out, *files = sys.argv[1:]
probe = f'{root}/.claude/skills/tcl-probe/tcl_probe.py'
def w140(o, found):
    if isinstance(o, dict):
        if o.get('code') == 'W140' and 'line1' in o: found.append((o['line1'], o['col1']))
        for v in o.values(): w140(v, found)
    elif isinstance(o, list):
        for v in o: w140(v, found)
    return sorted(set(found))
def one(a):
    p, r = a
    d = tempfile.mkdtemp(); q = shutil.copy(p, d)
    env = dict(os.environ, TCL_LSP_ROOT=root)
    run = lambda *x: json.loads(subprocess.run([sys.executable, probe, *x, '--require-fresh', '--json'], cwd=root, env=env, capture_output=True, text=True).stdout)
    t = subprocess.run([f'{shells}/tclsh{r}', q], capture_output=True, text=True, timeout=30)
    cli = w140(run('diag', q, '--dialect', f'tcl{r}', '--show-suppressed'), [])
    lsp = w140(run('lsp', 'diagnostics', q, '--language-id', f'tcl{r}', '--settle'), [])
    raises = 'could not find interpreter' in t.stderr + t.stdout
    fmt = lambda v: ','.join(f'{l}:{c}' for l, c in v)
    return os.path.basename(p), r, 'raises' if raises else 'ok', fmt(cli), fmt(lsp), 'agree' if cli == lsp and bool(cli) == raises else 'DIFFERS'
with f.ThreadPoolExecutor(3) as ex, open(out, 'w', buffering=1) as o:
    print('fixture', 'tcl', 'tclsh', 'cli_1based', 'lsp_1based', 'verdict', sep='\t', file=o)
    for row in ex.map(one, [(p, r) for p in files for r in ('8.4', '8.5', '8.6', '9.0', '9.1')]): print(*row, sep='\t', file=o)
