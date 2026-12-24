"""Probe completion at many positions in one server session (raw JSON-RPC). '|' marks the caret."""
import sys, json, tempfile, pathlib
sys.path.insert(0, '/home/user/tcl-lsp/.claude/skills/tcl-probe')
import tcl_probe as tp
REG = {'length': 'Return number of characters.'}
S, C = 'string', 'clock'
CASES = [  # name, lang ('' = every Tcl), source, expect registry subcommands?
 ('root', '', 'set c [string le|]\n', 1),
 ('nested-proc', '', 'proc outer {} {proc inner {} {return [string le| abc]}; return [inner]}\nputs [outer]\n', 1),
 ('nested3', '', 'proc a {} {proc b {} {proc c {} {return [string le| abc]}}}\n', 1),
 ('nested-if', '', 'proc a {} {if {1} {proc b {} {return [string le| abc]}}}\n', 1),
 ('ns-proc-nested', '', 'namespace eval n {proc a {} {proc b {} {return [string le| abc]}}}\n', 1),
 ('apply-bracket', '', 'puts [apply {{} {return [string le| abc]}}]\n', 1),
 ('apply-stmt', '', 'apply {{} {return [string le| abc]}}\n', 1),
 ('apply-in-proc', '', 'proc p {} {apply {{x} {return [string le| abc]}} 1}\n', 1),
 ('apply-bracket-in-proc', '', 'proc p {} {return [apply {{x} {return [string le| abc]}} 1]}\n', 1),
 ('apply-ns', '', 'namespace eval n {}\napply {{} {return [string le| abc]} n}\n', 1),
 ('uplevel0', '', 'proc p {} {uplevel 0 {set r [string le| abc]}; return $r}\nputs [p]\n', 1),
 ('uplevel1', '', 'proc p {} {uplevel 1 {set r [string le| abc]}}\np\n', 1),
 ('uplevel-implicit', '', 'proc p {} {uplevel {set r [string le| abc]}}\np\n', 1),
 ('uplevel#0', '', 'proc p {} {uplevel #0 {set r [string le| abc]}}\np\n', 1),
 ('uplevel-bracket', '', 'proc p {} {return [uplevel 1 {set r [string le| abc]}]}\np\n', 1),
 ('expr-index', '', 'set a(3) 7\nputs [expr {$a([string le| abc])}]\n', 1),
 ('expr-plain', '', 'puts [expr {[string le| abc] + 1}]\n', 1),
 ('expr-stmt', '', 'expr {[string le| abc] + 1}\n', 1),
 ('if-cond', '', 'if {[string le| abc] > 1} {}\n', 1),
 ('if-cond-index', '', 'if {$a([string le| abc]) > 1} {}\n', 1),
 ('while-cond-proc', '', 'proc p {} {while {[string le| abc] > 9} {}}\n', 1),
 ('index', '', 'set c $a([string le|])\n', 1),
 ('index-open', '', 'set c $a([string le|\n', 1),
 ('index-open-eof', '', 'set c $a([string le|', 1),
 ('index-open-paren', '', 'set c $a([string le|]\n', 1),
 ('open-bracket', '', 'set c [string le|\n', 1),
 # controls
 ('n-braced', '', 'set c {[string le|]}\n', 0),
 ('n-escaped', '', 'set c $a(\\[string le|\\])\n', 0),
 ('n-expr-braced', '', 'expr {{[string le|]} eq 1}\n', 0),
 ('n-shadow-nested', '', 'namespace eval n {proc string {a b} {return local}\nproc a {} {proc b {} {return [string le| abc]}}}\n', 0),
 ('n-apply-shadow', '', 'namespace eval n {proc string {a b} {return local}}\napply {{} {return [string le| abc]} n}\n', 0),
 ('n-uplevel-shadow', '', 'namespace eval n {proc string {a b} {return local}\nproc go {} {p}}\nproc p {} {uplevel 1 {set r [string le| abc]}}\nn::go\n', 0),
 ('n-apply-rebound', '', 'proc apply {args} {}\napply {{} {return [string le| abc]}}\n', 0),
 ('n-uplevel-rebound', '', 'proc uplevel {args} {}\nproc p {} {uplevel 1 {set r [string le| abc]}}\n', 0),
 ('n-expr-rebound', '', 'rename expr {}\nproc expr {a} {}\nputs [expr {[string le| abc]}]\n', 0),
 ('n-inner-proc-rebound', '', 'proc outer {} {proc inner {} {return [string le| abc]}}\nrename proc {}\n', 0),
 ('n-lambda-params', '', 'apply {{[string le|]} {return 1}} 1\n', 0),
 # iRules
 ('i-expr', 'tcl-irule', 'when CLIENT_ACCEPTED {\n if {[clock s|] > 1} {}\n}\n', 1),
 ('i-expr-index', 'tcl-irule', 'when CLIENT_ACCEPTED {\n set r [expr {$a([clock s|])}]\n}\n', 1),
 ('i-plain', 'tcl-irule', 'when CLIENT_ACCEPTED {\n set c [clock s|]\n}\n', 1),
 ('x-apply-ns-shadow', '', 'namespace eval m {proc string {a b} {}}\napply {{} {namespace eval m {set r [string le| abc]}}}\n', 0),
 ('x-expr-eq-brace', '', 'puts [expr {1=={[string le| abc]}}]\n', 0),
 ('x-expr-quoted', '', 'puts [expr {"[string le| abc]" eq {}}]\n', 1),
 ('x-elseif', '', 'if {0} {} elseif {[string le| abc]} {}\n', 1),
 ('x-for', '', 'for {set i 0} {$i<[string le| abc]} {incr i} {}\n', 1),
 ('x-nested-expr', '', 'puts [expr {[expr {[string le| abc]+1}]}]\n', 1),
 ('x-bracket-if', '', 'puts [if {[string le| abc]} {set x 1}]\n', 1),
 ('x-foreach-index', '', 'foreach x $a([string le| abc]) {}\n', 1),
 ('x-method-nested-proc', '', 'oo::class create C {method m {} {proc z {} {return [string le| abc]}}}\n', 0),
 ('x-uplevel-in-ns', '', 'namespace eval n {proc p {} {uplevel 1 {if {1} {set r [string le| abc]}}}}\n', 1),
 ('x-apply-rename', '', 'proc f {} {}\napply {{} {rename string {}; set r [string le| abc]}}\n', 0),
 ('o-poison-uplevel', '', 'proc p {x} {uplevel 1 $x}\nset c [string le| abc]\n', 1),
 ('o-poison-apply', '', 'puts [apply {{} {set x 1}}]\nset c $a([string le|])\n', 1),
 ('o-poison-implicit', '', 'proc p {} {uplevel {set x 1}}\nproc q {} {return [string le| abc]}\n', 1),
 ('o-open-index-expr', '', 'if {$a([string le|) > 1} {}\n', 1),
 ('o-eval', '', 'eval {set c [string le| abc]}\n', 1),
 ('i-open-index', 'tcl-irule', 'when CLIENT_ACCEPTED {\n set c $a([clock s|\n}\n', 1),
 ('i-open-index-eof', 'tcl-irule', 'when CLIENT_ACCEPTED {\n set c $a([clock s|', 1),
]
def main():
    server = sys.argv[1]; langs = sys.argv[2].split(',')
    d = pathlib.Path(tempfile.mkdtemp(prefix='comp'))
    jobs = [(n, l, s, e) for n, L, s, e in CASES if n.startswith('n-shadow') or n.startswith('n-expr-b') for l in ([L] if L else langs)]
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
