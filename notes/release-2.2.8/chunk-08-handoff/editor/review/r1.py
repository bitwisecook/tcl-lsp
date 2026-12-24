"""Probe completion at many positions in one server session (raw JSON-RPC). '|' marks the caret."""
import sys, json, tempfile, pathlib
sys.path.insert(0, '/home/user/tcl-lsp/.claude/skills/tcl-probe')
import tcl_probe as tp
REG = {'length': 'Return number of characters.'}
S, C = 'string', 'clock'
CASES = [
 ('expr-concat-brace','','expr "\\{" {[string le| abc]} "\\} eq 1"\n',0),
 ('expr-concat-brace2','','puts [expr \\{ {[string le| abc]} \\}]\n',0),
 ('expr-concat-quote','','puts [expr {"a} {[string le| abc]} {"}]\n',0),
 ('upl-dynproc','','set n ::m::string\nproc $n {a b} {}\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',0),
 ('upl-dynproc-ns','','proc mk {n} {namespace eval $n {proc string {a b} {}}}\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',0),
 ('upl-dynproc-ns2','','proc mk {n} {proc ${n}::string {a b} {}}\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',0),
 ('upl-class','','namespace eval n {oo::class create string {}}\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',0),
 ('upl-class-named','','namespace eval n {oo::class create string {}\nproc p {} {set r [string le| abc]}}\n',0),
 ('upl-coro','','namespace eval n {coroutine string foo}\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',0),
 ('upl-ens','','namespace eval n {namespace ensemble create -command string -map {length ::x}}\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',0),
 ('upl-ens-ns','','namespace eval n {namespace eval string {namespace export a; proc a {} {}; namespace ensemble create}}\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',0),
 ('upl-alias','','interp alias {} ::n::string {} foo\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',0),
 ('upl-rename','','proc f {} {}\nrename f ::n::string\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',0),
 ('upl-interpcreate','','namespace eval n {interp create string}\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',0),
 ('upl-objcreate','','namespace eval n {oo::class create C {}; C create string}\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',0),
 ('upl-objproc','','oo::class create C {constructor {} {proc string {a b} {return local}}\nmethod m {} {p}}\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',0),
 ('upl-objforward','','oo::class create C {method m {} {p}}\noo::objdefine [C new] {}\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',1),
 ('upl-eval','','eval $x\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',9),
 ('root-eval','','eval $x\nset r [string le| abc]\n',9),
 ('upl-source','','source x.tcl\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',9),
 ('upl-path','','namespace eval n {namespace path ::m}\nnamespace eval m {proc string {a b} {}}\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',0),
 ('upl-import','','namespace eval m {proc string {a b} {}; namespace export *}\nnamespace eval n {namespace import ::m::*}\nproc p {} {uplevel 1 {set r [string le| abc]}}\n',0),
 ('upl-multi','','proc p {} {uplevel 1 set r {[string le| abc]}}\n',0),
 ('upl-multi2','','proc p {} {uplevel 1 {set r [string le| abc]} foo}\n',0),
 ('upl-level-word','','proc p {} {uplevel {[string le| abc]} {set x 1}}\n',0),
 ('upl-in-method','','oo::class create C {method m {} {uplevel 1 {set r [string le| abc]}}}\n',1),
 ('apply-in-method','','oo::class create C {method m {} {apply {{} {set r [string le| abc]}}}}\n',1),
 ('apply-in-method-proc','','oo::class create C {method m {} {apply {{} {proc z {} {set r [string le| abc]}}}}}\n',9),
 ('expr-in-method','','oo::class create C {method m {} {expr {[string le| abc]}}}\n',1),
 ('expr-in-method-localstr','','oo::class create C {constructor {} {proc string {a b} {}}\nmethod m {} {expr {[string le| abc]}}}\n',0),
 ('plain-in-method-localstr','','oo::class create C {constructor {} {proc string {a b} {}}\nmethod m {} {set x [string le| abc]}}\n',0),
 ('apply-comment','','apply {\n{}\n# c\n{set r [string le| abc]}}\n',0),
 ('apply-dyn-ns','','apply {{} {set r [string le| abc]} $n}\n',0),
 ('apply-4','','apply {{} {set r [string le| abc]} n m}\n',0),
 ('apply-comment-body','','apply {{} {# [string le| abc]\n}}\n',0),
 ('upl-comment-body','','proc p {} {uplevel 1 {# [string le| abc]\n}}\n',0),
 ('expr-comment','','puts [expr {1 # [string le| abc]\n}]\n',0),
 ('expr-esc','','puts [expr {"\\[string le| abc]"}]\n',0),
 ('expr-brace-in-quote','','puts [expr {"{[string le| abc]}"}]\n',1),
 ('expr-brvar','','puts [expr {${a([string le| abc])}}]\n',0),
 ('expr-invalid','','puts [expr {[string le| abc] +}]\n',0),
 ('idx-brvar','','set c ${a([string le| abc])}\n',0),
 ('idx-inbrace-open','','set c {$a([string le|}\n',0),
 ('idx-quoted-open','','set c "$a([string le|"\n',9),
 ('idx-comment','','# $a([string le|])\n',0),
 ('idx-swallow','','set c $a([string le|\nproc string {a b} {}\n',9),
 ('idx-swallow-br','','set c [string le|\nproc string {a b} {}\n',9),
 ('idx-swallow2','','set c $a(x\nset z {[string le| abc]}\n',0),
 ('idx-swallow3','','set c $a(x\nputs hello; # [string le| abc]\n',0),
 ('idx-swallow4','','set c $a(x\nproc f {} {return [string le| abc]}\n',9),
 ('idx-swallow5','','proc q {} {set c $a(x\nset z {[string le| abc]}\n}\n',0),
 ('idx-swallow6','','proc q {} {puts $a(\n# try [string le| abc]\n}\n',0),
 ('ns-inproc','','proc a {} {namespace eval n {proc b {} {set r [string le| abc]}}}\nnamespace eval n {proc string {a b} {}}\n',0),
 ('nested-qual','','proc a {} {proc n::b {} {set r [string le| abc]}}\nnamespace eval n {proc string {a b} {}}\n',0),
 ('nested-qual-abs','','namespace eval k {proc a {} {proc ::n::b {} {set r [string le| abc]}}}\nproc ::n::string {a b} {}\n',0),
 ('nested-qual-rel','','namespace eval k {proc a {} {proc n::b {} {set r [string le| abc]}}}\nproc ::k::n::string {a b} {}\n',0),
 ('nested-qual-ok','','proc a {} {proc n::b {} {set r [string le| abc]}}\n',9),
 ('nested-apply-ns','','namespace eval n {proc string {a b} {}}\napply {{} {proc z {} {set r [string le| abc]}} n}\n',0),
 ('snit','','package require snit\nsnit::type T {method m {} {proc z {} {set r [string le| abc]}}}\n',0),
 ('interp-eval','','interp eval $i {proc a {} {proc b {} {set r [string le| abc]}}}\n',0),
 ('interp-eval-uplevel','','interp eval $i {uplevel 0 {set r [string le| abc]}}\n',0),
 ('interp-eval-apply','','interp eval $i {apply {{} {set r [string le| abc]}}}\n',0),
 ('interp-eval-expr','','interp eval $i {expr {[string le| abc]}}\n',0),
 ('interp-eval-br-expr','','puts [interp eval $i {expr {[string le| abc]}}]\n',0),
 ('data-expr','','set x {expr {[string le| abc]}}\n',0),
 ('expr-in-comment-body','','if {1} {# expr {[string le| abc]}\n}\n',0),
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
