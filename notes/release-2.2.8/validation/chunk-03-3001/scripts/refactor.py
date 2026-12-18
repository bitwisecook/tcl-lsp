#!/usr/bin/env python3
"""Inline-proc / extract-proc checks over frame-sensitive and safe bodies, on both binaries.

usage: refactor.py            -> results/refactor.json, refactor/<label>/*.tcl (refactored sources)
For each case: ask the language server for the code action, record refused (disabled reason) or
allowed, apply the edit when allowed and run original and refactored under tclsh 8.4-9.1.
"""
import json, os, subprocess, sys, tempfile
from pathlib import Path
sys.path.insert(0, '/home/user/tcl-lsp/.claude/skills/lsp-client')
import lsp_client as L

root = Path(__file__).resolve().parent.parent
BINS = {'fixed': '/home/user/rc/target/debug/tcl-lsp-server', 'base': '/home/user/rc4/target/debug/tcl-lsp-server'}
VERS = ['8.4', '8.5', '8.6', '9.0', '9.1']

# (id, body, expect)   expect: 'refuse' = frame-sensitive, 'allow' = safe
FS = [
 ('level', 'puts [info level]'), ('level_q', 'puts "[info level]"'), ('level_expr', 'puts [expr {[info level]}]'),
 ('level_join', 'puts [expr {[info} {level]}]'), ('level_join2', 'puts [expr 0 + {[info level]}]'),
 ('level_exprq', 'puts [expr "[info level]"]'), ('level_set', 'set x [info level]; puts $x'),
 ('level_list', 'puts [lindex [list [info level]] 0]'), ('level_cat', 'puts [string cat [info level]]'),
 ('level_if', 'if {[info level] > 1} {puts deep}'), ('frame', 'puts [info frame]'),
 ('locals', 'puts [lsort [info locals]]'), ('vars', 'puts [lsort [info vars]]'), ('nscur', 'puts [namespace current]'),
 ('uplevel', 'uplevel 1 {puts hi}'), ('upvar', 'upvar 1 zz y; puts [info exists y]'),
 ('uplevel_lvl', 'puts [uplevel 1 {info level}]'), ('apply_lvl', 'puts [apply {{} {info level}}]'),
 ('eval_lvl', 'puts [eval {info level}]'), ('eval_lvl2', 'eval puts \\[info level\\]'),
 ('subst_lvl', 'puts [subst {[info level]}]'), ('foreach_lvl', 'foreach i 1 {puts [info level]}'),
 ('catch_lvl', 'catch {puts [info level]}'), ('expr_eq', 'puts [expr {[info level] == 2}]'),
 ('if_lvl', 'puts [if 1 {info level}]'), ('nseval_lvl', 'puts [namespace eval ::ns {info level}]'),
 ('level0', 'puts [info level 0]'), ('levelm1', 'puts [info level -1]'), ('level_list2', 'set l [list [info level]]; puts $l'),
 ('level_str', 'puts "L=[info level]"'), ('level_dict', 'puts [dict create a [info level]]'),
 ('level_fmt', 'puts [format %d [info level]]'), ('level_switch', 'switch [info level] {2 {puts two} default {puts other}}'),
 ('level_while', 'while {[info level] > 5} {}; puts done'), ('level_for', 'for {set i [info level]} {$i < 3} {incr i} {puts $i}'),
 ('level_strlen', 'puts [expr {[string length [info level]]}]'), ('level_map', 'puts [string map [list x [info level]] x]'),
 ('level_join3', 'puts [join [list [info level] 3]]'), ('level_idx', 'puts [lindex {a b c} [info level]]'),
 ('level_expr_in_if', 'if {[expr {[info level]}] > 0} {puts yes}'),
 ('level_nested_br', 'puts [string length [string cat [info level] x]]'),
 ('level_in_proc_arg', 'puts [list [info level] [info level 0]]'),
 ('level_expr_multi', 'puts [expr {1 + [info level]}]'), ('level_expr_multi2', 'puts [expr 1 + {[info level]} + 2]'),
 ('level_expr_vars', 'set a [expr {[info level] * 2}]; puts $a'),
 ('info_exists', 'puts [info exists x]'), ('info_args', 'puts [info args f]'), ('info_script', 'puts [file tail [info script]]'),
 ('info_vars_ns', 'puts [info vars ::ns::*]'), ('info_level_catch2', 'puts [catch {info level 5} r]'),
 ('upvar_name', 'set nm x; upvar 1 $nm y; puts [info exists y]'),
 ('uplevel_expr', 'puts [expr {[uplevel 1 {info level}]}]'),
 ('namespace_which', 'puts [namespace which -command f]'),
 ('info_frame_expr', 'puts [expr {[info frame] > 0}]'),
 ('trace_info', 'puts [trace info variable x]'),
 ('return_level', 'return -level 0 [info level]'),
 ('global_decl', 'global gg; puts [info exists gg]'),
 ('variable_decl', 'variable vv; puts [info exists vv]'),
 ('nsupvar', 'namespace upvar ns n y; puts [info exists y]'),
]
SAFE = [
 ('puts_const', 'puts hello'), ('puts_expr', 'puts [expr {2 * 3}]'), ('puts_str', 'puts [string toupper abc]'),
 ('puts_list', 'puts [list a b c]'), ('puts_len', 'puts [string length abc]'), ('if_const', 'if {1 > 0} {puts pos} else {puts neg}'),
 ('puts_fmt', 'puts [format %d 7]'), ('puts_idx', 'puts [lindex {a b c} 1]'), ('puts_join', 'puts [join {a b} ,]'),
 ('puts_lsort', 'puts [lsort {c b a}]'), ('puts_dict', 'puts [dict create a 1]'), ('puts_x2', 'puts one; puts two'),
 ('puts_a', 'puts $a'), ('puts_expr_a', 'puts [expr {$a + 1}]'), ('puts_len_a', 'puts [string length $a]'),
 ('puts_list_a', 'puts [list $a $a]'), ('if_a', 'if {$a > 0} {puts pos} else {puts neg}'),
 ('puts_q_a', 'puts "x=$a"'), ('puts_fmt_a', 'puts [format %d $a]'), ('puts_idx_a', 'puts [lindex [list $a b] 0]'),
]


def inline_src(body):
    return 'proc f {a} {\n    %s\n}\nproc g {} {\n    f 1\n}\ng\n' % body, (4, 4)


def extract_src(body):
    return 'proc g {} {\n    set x 1\n    %s\n    puts $x\n}\ng\n' % body, None


def apply_edits(text, edits):
    lines = text.split('\n')
    offs = [0]
    for l in lines:
        offs.append(offs[-1] + len(l) + 1)
    def off(p):
        return offs[p['line']] + p['character']
    for e in sorted(edits, key=lambda e: off(e['range']['start']), reverse=True):
        text = text[:off(e['range']['start'])] + e['newText'] + text[off(e['range']['end']):]
    return text


def tclsh(v, path):
    try:
        p = subprocess.run([str(Path.home() / f'.local/bin/tclsh{v}'), path.name], stdin=subprocess.DEVNULL,
                           capture_output=True, timeout=10, cwd=str(path.parent))
        return (p.returncode, p.stdout.decode(errors='replace'), p.stderr.decode(errors='replace').split('\n', 1)[0])
    except subprocess.TimeoutExpired:
        return ('TIMEOUT', '', '')


results = {}
PREV = {}
for _l in ('fixed', 'base'):
    _f = root / 'results' / ('refactor-%s.json' % _l)
    if os.environ.get('RETRY') and _f.exists():
        PREV[_l] = json.loads(_f.read_text())[_l]
cases = []
for kind in ('inline', 'extract'):
    for cid, body in FS:
        cases.append((kind, cid, body, 'refuse'))
    for cid, body in SAFE:
        cases.append((kind, cid, body, 'allow'))

SEL = sys.argv[1:] or list(BINS)
for label, binp in BINS.items():
    if label not in SEL: continue
    out = root / 'refactor' / label
    out.mkdir(parents=True, exist_ok=True)
    work = out / 'work'
    work.mkdir(exist_ok=True)
    emptyroot = out / 'root'; emptyroot.mkdir(exist_ok=True)
    c = L.LspClient(str(emptyroot), [binp]); c.start(); L.initialize(c)
    for kind, cid, body, expect in cases:
        name = f'{kind}_{cid}'
        if label in PREV and PREV[label].get(name, {}).get('outcome', 'ERROR') != 'ERROR':
            results.setdefault(label, {})[name] = PREV[label][name]; continue
        src, _ = inline_src(body) if kind == 'inline' else extract_src(body)
        path = work / (name + '.tcl')
        path.write_text(src)
        uri, content = L.open_document(c, str(path))
        if kind == 'inline':
            rng = {'start': {'line': 4, 'character': 4}, 'end': {'line': 4, 'character': 4}}
            prefix = 'Inline proc'
        else:
            ln = 2
            rng = {'start': {'line': ln, 'character': 4}, 'end': {'line': ln, 'character': 4 + len(body)}}
            prefix = 'Extract selection into proc'
        try:
            r = c.send_request('textDocument/codeAction', {'textDocument': {'uri': uri}, 'range': rng, 'context': {'diagnostics': []}}, timeout=300)
        except Exception as e:
            results.setdefault(label, {})[name] = {'kind': kind, 'expect': expect, 'outcome': 'ERROR', 'detail': str(e)}
            continue
        acts = [a for a in (r or []) if a['title'].startswith(prefix)]
        rec = {'kind': kind, 'expect': expect, 'body': body}
        if not acts:
            rec['outcome'] = 'NO_ACTION'
        else:
            a = acts[0]
            if a.get('disabled'):
                rec['outcome'] = 'REFUSED'; rec['reason'] = a['disabled']['reason']
            else:
                edits = [e for es in a['edit']['changes'].values() for e in es]
                new = apply_edits(content, edits)
                rec['outcome'] = 'ALLOWED'
                npath = out / (name + '.after.tcl')
                npath.write_text(new)
                rec['after'] = new
                diffs = []
                for v in VERS:
                    o = tclsh(v, path); n = tclsh(v, npath)
                    if o != n:
                        diffs.append({'v': v, 'orig': o, 'after': n})
                rec['behaviour_differs'] = diffs
        results.setdefault(label, {})[name] = rec
        if len(results[label]) % 20 == 0:
            (root / 'results' / ('refactor-%s.partial.json' % label)).write_text(json.dumps(results, indent=1, sort_keys=True))
    try:
        c.shutdown()
    except Exception as e:
        print('shutdown failed', e)
    print(label, 'done')
(root / 'results' / ('refactor-%s.json' % '-'.join(SEL))).write_text(json.dumps(results, indent=1, sort_keys=True))
from collections import Counter
for label, d in results.items():
    print(label, Counter((r['kind'], r['expect'], r['outcome'], bool(r.get('behaviour_differs'))) for r in d.values()))
