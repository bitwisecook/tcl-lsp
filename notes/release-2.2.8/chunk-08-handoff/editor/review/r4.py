"""Probe completion at many positions in one server session (raw JSON-RPC). '|' marks the caret."""
import sys, json, tempfile, pathlib
sys.path.insert(0, '/home/user/tcl-lsp/.claude/skills/tcl-probe')
import tcl_probe as tp
REG = {'length': 'Return number of characters.'}
S, C = 'string', 'clock'
CASES = [
 ('snitproc-nested','','snit::type T {proc h {} {proc z {} {set r [string le| abc]}}}\n',0),
 ('itclproc-nested','','itcl::class T {proc h {} {proc z {} {set r [string le| abc]}}}\n',0),
 ('nsdyn-nested','','namespace eval $n {proc a {} {proc b {} {set r [string le| abc]}}}\n',0),
 ('nsdyn-apply','','namespace eval $n {apply {{} {set r [string le| abc]}}}\n',9),
 ('real-swallow','','proc a {} {\n  set x $cfg(\n  if {$y} { puts {usage: [string le|]} }\n}\n',0),
 ('real-swallow-shadow2','','namespace eval app {\nproc string {op s} {return local}\nproc a {} {\n  set x $cfg(\n  return [string le| abc]\n}\n}\n',0),
 ('swallow-ns-shadow','','set x $cfg(\nnamespace eval app {proc string {a b} {}\nproc a {} {return [string le| abc]}}\n',0),
 ('swallow-ctrl','','set x $cfg(a)\nnamespace eval app {proc string {a b} {}\nproc a {} {return [string le| abc]}}\n',0),
 ('swallow-brkt-ctrl','','set c [foo\nputs {[string le| abc]}\n',0),
 ('swallow-brkt-in-idx','','set c $a([foo\nputs {[string le| abc]}\n',0),
 ('swallow-lsb','','set c $a([foo\nputs [string le| abc]\n',9),
 ('regexpfn','','if {[regexp {$x(} $y]} {}\nputs {[string le| abc]}\n',0),
 ('dynhead-common','','proc run {cmd args} {$cmd {*}$args}\nrun rename string s2\nputs [apply {{} {string le|}}]\n',9),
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
