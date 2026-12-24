"""Probe completion at many positions in one server session (raw JSON-RPC). '|' marks the caret."""
import sys, json, tempfile, pathlib
sys.path.insert(0, '/home/user/tcl-lsp/.claude/skills/tcl-probe')
import tcl_probe as tp
REG = {'length': 'Return number of characters.'}
S, C = 'string', 'clock'
CASES = [
 ('ns-coro-direct','','namespace eval n {coroutine string foo\nproc p {} {set r [string le| abc]}}\n',0),
 ('ns-interp-direct','','namespace eval n {interp create string\nproc p {} {set r [string le| abc]}}\n',0),
 ('swallow-shadow','','set c $a(\nproc string {a b} {return local}\nputs [string le| abc]\n',0),
 ('swallow-comment','','set c $a(x\n# old: [string le| abc]\nputs hi\n',0),
 ('swallow-comment2','','proc p {} {\n  set c $a(\n  # e.g. [string le|]\n}\n',0),
 ('swallow-regexp','','set c $a(\nregexp {^[string le|]$} $x\n',0),
 ('swallow-in-if','','if {1} {\n set c $a(\n regexp {^[string le|]$} $x\n}\n',0),
 ('swallow-ref','','set c $a(1)\nregexp {^[string le|]$} $x\n',0),
 ('swallow-str','','puts "cost $a(b"\nputs {[string le| x]}\n',0),
 ('dynhead-root','','set r rename\n$r string s2\nset z [string le| abc]\n',0),
 ('dynhead-upl','','set r rename\n$r string s2\nproc p {} {uplevel 1 {set z [string le| abc]}}\n',0),
 ('dynhead-apply','','set r rename\n$r string s2\nputs [apply {{} {set z [string le| abc]}}]\n',0),
 ('expand-upl','','{*}[list rename string s2]\nproc p {} {uplevel 1 {set z [string le| abc]}}\n',0),
 ('evallist-upl','','eval [list rename string s2]\nproc p {} {uplevel 1 {set z [string le| abc]}}\n',0),
 ('evallist-root','','eval [list rename string s2]\nset z [string le| abc]\n',0),
 ('evallist-apply','','eval [list rename string s2]\napply {{} {set z [string le| abc]}}\n',0),
 ('evalbr-apply','','eval {rename string s2}\napply {{} {set z [string le| abc]}}\n',0),
 ('uplvar-upl','','proc wrap {b} {uplevel 1 $b}\nwrap {rename string s2}\nproc p {} {uplevel 1 {set z [string le| abc]}}\n',0),
 ('nseval-dyn-apply','','namespace eval $n {proc string {a b} {}}\napply {{} {set z [string le| abc]} n}\n',0),
 ('oohelpers','','namespace eval oo::Helpers {proc string {a b} {}}\noo::class create C {method m {} {apply {{} {set z [string le| abc]}}}}\n',0),
 ('head-braced','','puts [expr {[{string} le| abc]}]\n',9),
 ('uni','','puts "é日本𝄞"; puts [expr {"é𝄞[string le| é]" eq {𝄞}}]\n',1),
 ('uni-idx','','set c $é(𝄞[string le| é])\n',9),
 ('uni-idx2','','set c $a(𝄞é[string le| é])\n',1),
 ('uni-idx-open','','set c $a(𝄞é[string le| é𝄞',1),
 ('uni-apply','','puts [apply {{é} {set 𝄞 [string le| é]} n} 𝄞]\n',1),
 ('bsnl-expr','','puts [expr {1 + \\\n [string le| abc]}]\n',1),
 ('bsnl-apply','','puts [apply {{x} \\\n {set z [string le| abc]}} 1]\n',1),
 ('bsnl-apply2','','apply {{x} \\\n {set z [string le| abc]}} 1\n',1),
 ('bsnl-upl','','uplevel 1 {set \\\n z [string le| abc]}\n',1),
 ('global-upl','','proc p {} {::uplevel 1 {set z [string le| abc]}}\n',1),
 ('global-apply','','::apply {{} {set z [string le| abc]}}\n',1),
 ('ns-apply-local','','namespace eval n {proc apply {a} {}\nproc p {} {apply {{} {set z [string le| abc]}}}}\n',0),
 ('ns-uplevel-local-br','','namespace eval n {proc uplevel {a} {}\nproc p {} {set x [uplevel {set z [string le| abc]}]}}\n',0),
 ('ns-expr-local-br','','namespace eval n {proc expr {a} {}\nproc p {} {set x [expr {[string le| abc]}]}}\n',0),
 ('upl-ns-expr-local','','namespace eval n {proc expr {a} {}}\nproc p {} {uplevel 1 {set x [expr {[string le| abc]}]}}\n',0),
 ('apply-lsemi','','apply {{} {set z [string le| abc]};}\n',0),
 ('stub','','# tcl-lsp: stub string {a b}\napply {{} {set z [string le| abc]}}\n',9),
 ('ooclass-upl-shadow','','oo::class create C {method string {a b} {}\nmethod m {} {uplevel 1 {my string le|}}}\n',0),
 ('swallow-idx-upl-end','','proc p {} {uplevel 1 {set c $a([string le|}}\n',1),
 ('apply-open','','apply {{} {set c $a([string le|}}\n',1),
 ('apply-br-open','','puts [apply {{} {set c $a([string le|}}]\n',1),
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
