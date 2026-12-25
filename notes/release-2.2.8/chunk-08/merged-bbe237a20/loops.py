"""usage: loops.py SERVER. '@' marks the cursor; output must be unchanged by the rename."""
import sys, pathlib, tempfile, subprocess, re
src = open('ren.py').read().split('def one(')[0]; sys.argv += ['1']; exec(src)
P = {
 'plain': 'foreach n {p1 p2} {proc $n {} {return hit}}\nputs [@p1][p2]\n',
 'plain-word': 'foreach n {@p1 p2} {proc $n {} {return hit}}\nputs [p1][p2]\n',
 'second': 'foreach n {p1 p2} {proc $n {} {return hit}}\nputs [p1][@p2]\n',
 'abs': 'foreach n {p1 p2} {proc ::$n {} {return hit}}\nputs [@p1][p2]\n',
 'abs-words': 'foreach n {::p1 ::p2} {proc $n {} {return hit}}\nputs [@p1][p2]\n',
 'in-ns': 'namespace eval N {foreach n {p1 p2} {proc $n {} {return hit}}}\nputs [N::@p1][N::p2]\n',
 'ns-prefix': 'namespace eval a {}\nnamespace eval b {}\nforeach n {a b} {proc ${n}::work {} {return hit}}\nputs [a::@work][b::work]\n',
 'ns-prefix-abs': 'namespace eval a {}\nnamespace eval b {}\nforeach n {a b} {proc ::${n}::work {} {return hit}}\nputs [a::@work][b::work]\n',
 'ns-prefix-decl': 'namespace eval a {}\nnamespace eval b {}\nforeach n {a b} {proc ${n}::@work {} {return hit}}\nputs [a::work][b::work]\n',
 'ns-eval': 'foreach n {a b} {namespace eval $n {proc work {} {return hit}}}\nputs [a::@work][b::work]\n',
 'ns-eval-decl': 'foreach n {a b} {namespace eval $n {proc @work {} {return hit}}}\nputs [a::work][b::work]\n',
 'prefix': 'foreach n {a b} {proc do_$n {} {return hit}}\nputs [@do_a][do_b]\n',
 'suffix': 'foreach n {a b} {proc ${n}_do {} {return hit}}\nputs [@a_do][b_do]\n',
 'words-tail': 'namespace eval a {}\nnamespace eval b {}\nforeach n {a::work b::work} {proc $n {} {return hit}}\nputs [a::@work][b::work]\n',
 'two-vars': 'foreach {n v} {p1 1 p2 1} {proc $n {} [list return $v]}\nputs [@p1][p2]\n',
 'one': 'foreach n {p1} {proc $n {} {return hit}}\nputs [@p1]\n',
 'set': 'set n p1\nproc $n {} {return hit}\nputs [@p1]\n',
 'alias': 'proc t {} {return hit}\nforeach n {p1 p2} {interp alias {} $n {} t}\nputs [@p1][p2]\n',
 'body-calls': 'foreach n {p1 p2} {proc $n {} {return hit}}\nproc q {} {p1}\nputs [q][@p1][p2]\n',
 'used-as-data': 'foreach n {p1 p2} {proc $n {} {return hit}; puts [$n]}\nputs [@p1]\n',
}
def tcl(t): r = subprocess.run(['tclsh8.6'], input=t, capture_output=True, text=True, timeout=20); return r.stdout + '|' + r.stderr[:80]
bad = 0
for k, text in P.items():
    at = text.index('@'); s = text.replace('@', '')
    with tempfile.TemporaryDirectory() as t:
        u = (pathlib.Path(t).resolve()/'a.tcl'); u.write_text(s); u = u.as_uri(); root = u.rsplit('/', 1)[0]
        c = C(); c.req('initialize', {'processId': None, 'rootUri': root, 'workspaceFolders': [{'uri': root, 'name': 'w'}], 'capabilities': {}})
        c.w({'method': 'initialized', 'params': {}}); c.w({'method': 'textDocument/didOpen', 'params': {'textDocument': {'uri': u, 'languageId': 'tcl', 'version': 1, 'text': s}}})
        line = s.count('\n', 0, at); col = at - s.rfind('\n', 0, at) - 1
        r = c.req('textDocument/rename', {'textDocument': {'uri': u}, 'position': {'line': line, 'character': col}, 'newName': 'fresh'}); c.p.kill()
    if 'error' in r: print(f'{k:15} refused  ' + r['error']['message'].replace(root, '')[:90]); continue
    ed = (r['result'] or {}).get('changes', {}).get(u, [])
    if not ed: print(f'{k:15} no edits'); continue
    L = s.split('\n'); off = lambda p: sum(len(x)+1 for x in L[:p['line']]) + p['character']; o = s
    for e in sorted(ed, key=lambda e: -off(e['range']['start'])): o = o[:off(e['range']['start'])] + e['newText'] + o[off(e['range']['end']):]
    ok = tcl(s) == tcl(o); print(f'{k:15} {"right" if ok else "WRONG"}    {o!r}')
