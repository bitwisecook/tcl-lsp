"""Probe completion at many positions in one server session (raw JSON-RPC). '|' marks the caret."""
import sys, json, tempfile, pathlib
sys.path.insert(0, '/home/user/tcl-lsp/.claude/skills/tcl-probe')
import tcl_probe as tp
REG = {'length': 'Return number of characters.'}
S, C = 'string', 'clock'
CASES = [
 ('ok-root','','set c [string le| abc]\n',1),
 ('poison-uplevel','','proc p {x} {uplevel 1 $x}\nset c [string le| abc]\n',1),
 ('poison-uplevel-inproc','','proc p {x} {uplevel 1 $x}\nproc q {} {return [string le| abc]}\n',1),
 ('poison-uplevel-plain','','proc p {x} {uplevel 1 $x}\nstring le|\n',1),
 ('poison-apply','','puts [apply {{} {set x 1}}]\nset c [string le| abc]\n',1),
 ('poison-implicit','','proc p {} {uplevel {set x 1}}\nset c [string le| abc]\n',1),
 ('method-plain','','oo::class create C {method m {} {return [string le| abc]}}\n',1),
 ('method-proc','','oo::class create C {method m {} {proc z {} {return [string le| abc]}}}\n',1),
 ('eval','','eval {set c [string le| abc]}\n',1),
]
def main():
    server = sys.argv[1]; langs = sys.argv[2].split(',')
    d = pathlib.Path(tempfile.mkdtemp(prefix='comp'))
    jobs = [(n, l, s, e) for n, L, s, e in CASES for l in ([L] if L else langs)]
    files = []
    for i, (n, l, s, e) in enumerate(jobs):
        f = d / f'c{i}.{"irul" if l=="tcl-irule" else "tcl"}'
        f.write_text(s.replace('|', '', 1)); files.append(f)
    bad = 0
    with tp.LspSession(*mk(server, d)) as ses:
        for (n, l, s, e), f in zip(jobs, files):
            if l != 'tcl-irule' and n.find('apply') >= 0 and l == 'tcl8.4': continue
            uri = ses.open(f, l); ses.diagnostics_for(uri)
            pre = s[:s.index('|')]; pos = {'line0': pre.count('\n'), 'col0': len(pre) - pre.rfind('\n') - 1}
            r = tp.op_completion(ses, uri, pos)
            lab = {i['label']: i['detail'] for i in r['items']}
            got = lab.get('length') == REG['length'] if 'string' in s else ('seconds' in lab)
            ok = got == bool(e); bad += not ok
            print(f"{'ok ' if ok else 'BAD'} {l:9} {n:22} want={e} got={int(got)} n={r['count']}")
    print('bad', bad)
def mk(server, d):
    import inspect
    return (d, pathlib.Path(server).resolve())
main()
