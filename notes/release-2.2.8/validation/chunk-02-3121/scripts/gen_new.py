#!/usr/bin/env python3
"""Generate the new boundary fixtures for #3130 into fx3/ + fx3/manifest.tsv (id, group, expect, desc)."""
import itertools, sys
from pathlib import Path
root = Path(__file__).resolve().parent.parent
out = root / 'fx3'; out.mkdir(exist_ok=True)
rows = []
PRE = 'set j 2\nset n 0\nset v x\nset key a\nset s0 ""\nset fh [open /dev/null r]\nset d {}\nset l {}\nset st y\nproc cb {args} {}\n'

# binders: name -> (pre-lines, pre-block-open, post-block-close, wrapper(None|'param'))
def binder(kind, V):
    if kind == 'set':     return ('set %s 1' % V, '', '')
    if kind == 'foreach': return ('', 'foreach %s {1 2} {' % V, '}')
    if kind == 'lassign': return ('lassign {1 2} %s other' % V, '', '')
    if kind == 'gets':    return ('set bf [open /dev/null r]\ngets $bf %s\nclose $bf' % V, '', '')
    if kind == 'regexp':  return ('regexp {(\\d)} a1 m %s' % V, '', '')
    if kind == 'scan':    return ('scan 12 %%d %s' % V, '', '')
    if kind == 'bscan':   return ('binary scan "\\x01" c %s' % V, '', '')
    if kind == 'upvar':   return ('set ::gsrc 1\nupvar #0 gsrc %s' % V, '', '')
    if kind == 'global':  return ('set ::%s 1\nglobal %s' % (V, V), '', '')
    if kind == 'param':   return ('', '', '')
    raise KeyError(kind)

def emit(fid, group, expect, desc, body, params='', top=False, extra_top=''):
    if top:
        text = extra_top + body + '\n'
    else:
        text = extra_top + 'proc p {%s} {\n%s\n}\np%s\n' % (params, body, ' 1' if params else '')
    (out / f'{fid}.tcl').write_text(text)
    rows.append((fid, group, expect, desc))

A_WRITERS = {'set': 'set a($K) 1', 'incr': 'incr a($K)', 'append': 'append a($K) x', 'lappend': 'lappend a($K) v',
             'dictset': 'dict set a($K) x 1', 'multi': 'set a($K,$j) 1', 'expr': 'set a([expr {$K+1}]) 1'}
A_HOSTS = {'puts': 'puts [@@]', 'dq': 'puts "[@@] $v"', 'list': 'puts [list [@@] $v]', 'lappend': 'lappend res [@@]',
           'return': 'return [@@]', 'expr': 'expr {[@@] ne ""}', 'if': 'if {[@@] ne ""} {}', 'while': 'while {[@@] ne ""} {break}',
           'switch': 'switch -- [@@] {default {}}'}
ROT = ['list', 'lappend', 'return', 'expr', 'if', 'while', 'switch']
B_WRITERS = {'append': 'append st z', 'lappend': 'lappend l y', 'dictset': 'dict set d k y', 'set': 'set t 1',
             'gets': 'gets $fh line', 'incrarr': 'incr cnt($key)'}
B_HOSTS = {'puts': 'puts [list $x [@@]]', 'dq': 'puts "$x [@@]"', 'lappend': 'lappend res $x [@@]', 'return': 'return [list $x [@@]]',
           'expr': 'expr {[string length $x] + [string length [@@]]}', 'if': 'if {$x ne [@@]} {}', 'while': 'while {$x ne [@@]} {break}',
           'switch': 'switch -- $x "[@@]" {} default {}', 'rev': 'puts [list [@@] $x]'}
BROT = ['lappend', 'return', 'expr', 'if', 'while', 'switch', 'rev']

def build(kind, V, host, writer_text, variant, top=False):
    """Return (body, params) for binder kind and variant (ok|never|after|otherproc|unsetbefore|loopfirst)."""
    pre, o, c = binder(kind, V)
    hostline = host.replace('@@', writer_text)
    params = V if kind == 'param' and variant == 'ok' else ''
    if variant == 'ok':
        body = PRE + pre + '\n' + o + '\n' + hostline + '\n' + c
    elif variant == 'never':
        body = PRE + hostline
    elif variant == 'after':
        body = PRE + hostline + '\n' + (pre if kind != 'param' else 'set %s 1' % V) + '\n' + o + '\n' + c
    elif variant == 'otherproc':
        body = PRE + hostline
    elif variant == 'unsetbefore':
        body = PRE + (pre if kind != 'param' else 'set %s 1' % V) + '\n' + o + c + '\nunset %s\n' % V + hostline
    elif variant == 'loopfirst':
        body = PRE + 'for {set it 0} {$it < 2} {incr it} {\n' + hostline + '\n' + (pre if kind != 'param' else 'set %s 1' % V) + '\n' + o + c + '\n}'
    return body, params

def finish(fid, group, expect, desc, kind, V, host, wtext, variant, top=False):
    body, params = build(kind, V, host, wtext, variant)
    extra = ''
    if variant == 'otherproc':
        pre, o, c = binder(kind, V)
        extra = 'proc q {} {\n' + pre + '\n' + o + '\n' + c + '\n}\n' if kind != 'param' else 'proc q {%s} {}\n' % V
    if top and params == '':
        emit(fid, group, expect, desc, body, top=True, extra_top=extra)
    else:
        emit(fid, group, expect, desc, body, params=params, extra_top=extra)

n = 0
def nid(prefix):
    global n; n += 1; return f'{prefix}{n:04d}'

# ---- A: index variable of an array-element by-name writer
ABIND = ['set', 'foreach', 'lassign', 'gets', 'regexp', 'scan', 'upvar', 'global', 'param']
for bi, b in enumerate(ABIND):
    for wi, (wn, wt) in enumerate(A_WRITERS.items()):
        hosts = ['puts', 'dq', ROT[(bi + wi) % len(ROT)]]
        for hn in hosts:
            fid = nid('A')
            finish(fid + f'-{b}-{wn}-{hn}', 'A-idx-clear', 'clear', f'index var bound by {b}; writer {wn}; host {hn}', b, 'k',
                   A_HOSTS[hn], wt.replace('$K', '$k').replace('{$K+1}', '{$k+1}'), 'ok')
# top-level variant for set binder (write at top level; host not in proc)
for wn, wt in A_WRITERS.items():
    for hn, h in A_HOSTS.items():
        fid = nid('T')
        finish(fid + f'-top-{wn}-{hn}', 'A-idx-top-clear', 'clear', f'top-level, index var set; writer {wn}; host {hn}', 'set', 'k', h,
               wt.replace('$K', '$k'), 'ok', top=True)
# ---- A warn
for vi, variant in enumerate(['never', 'after', 'otherproc', 'unsetbefore', 'loopfirst']):
    for wi, (wn, wt) in enumerate(A_WRITERS.items()):
        for hn in ['puts', ROT[(vi + wi) % len(ROT)]]:
            kind = ['set', 'foreach', 'lassign', 'regexp', 'scan'][(vi + wi) % 5] if variant != 'never' else 'set'
            fid = nid('W')
            finish(fid + f'-{variant}-{kind}-{wn}-{hn}', 'A-idx-warn', 'warn', f'index var {variant} ({kind}); writer {wn}; host {hn}', kind, 'k',
                   A_HOSTS[hn], wt.replace('$K', '$k').replace('{$K+1}', '{$k+1}'), variant)
# ---- B: binder variable read next to other nested writers
BBIND = ['foreach', 'lassign', 'regexp', 'scan', 'bscan', 'gets', 'param']
for bi, b in enumerate(BBIND):
    for wi, (wn, wt) in enumerate(B_WRITERS.items()):
        for hn in ['puts', 'dq', BROT[(bi + wi) % len(BROT)]]:
            fid = nid('B')
            finish(fid + f'-{b}-{wn}-{hn}', 'B-binder-clear', 'clear', f'binder {b}; read x next to nested writer {wn}; host {hn}', b, 'x',
                   B_HOSTS[hn], wt, 'ok')
for vi, variant in enumerate(['never', 'after', 'otherproc', 'unsetbefore', 'loopfirst']):
    for wi, (wn, wt) in enumerate(B_WRITERS.items()):
        for hn in ['puts', BROT[(vi + wi) % len(BROT)]]:
            kind = ['foreach', 'lassign', 'regexp', 'scan', 'gets'][(vi + wi) % 5] if variant != 'never' else 'foreach'
            fid = nid('X')
            finish(fid + f'-{variant}-{kind}-{wn}-{hn}', 'B-binder-warn', 'warn', f'binder var {variant} ({kind}); nested writer {wn}; host {hn}', kind, 'x',
                   B_HOSTS[hn], wt, variant)
# ---- C: chan event / fileevent with other substituted scripts
SCRIPTS = {'coro': '[info coroutine]', 'list': '[list cb $s]', 'nscode': '[namespace code {cb}]', 'brace': '{cb}',
           'incr': '[incr n]', 'trim': '[string trim " x "]', 'join': '[join [list a b]]'}
LOOPS = {'while-eof': 'while {![eof $s]} {gets $s line}', 'for-eof': 'for {} {![eof $s]} {} {gets $s line}',
         'while-ne': 'while {$s ne ""} {gets $s line; break}', 'if-eof': 'if {![eof $s]} {gets $s line}'}
EV = {'chan': 'chan event $s writable', 'fileevent': 'fileevent $s writable'}
def cbind(kind):
    if kind == 'set': return ('set s [open /dev/null r+]', '', '', '')
    if kind == 'lassign': return ('lassign [list [open /dev/null r+]] s', '', '', '')
    if kind == 'foreach': return ('', 'foreach s [list [open /dev/null r+]] {', '}', '')
    if kind == 'param': return ('', '', '', 's')
for kind in ['set', 'lassign', 'foreach', 'param']:
    for en, ev in EV.items():
        for sn, sc in SCRIPTS.items():
            ln = list(LOOPS)[(len(rows)) % len(LOOPS)] if sn != 'coro' else None
            for lname in ([ln] if ln else list(LOOPS)):
                pre, o, c, params = cbind(kind)
                body = PRE + pre + '\n' + o + '\n' + ev + ' ' + sc + '\n' + LOOPS[lname] + '\n' + c + '\nclose $s'
                fid = nid('C') + f'-{kind}-{en}-{sn}-{lname}'
                if kind == 'param':
                    emit(fid, 'C-chan-clear', 'clear', f'channel {kind}; {en} {sn}; loop {lname}', body, params='s')
                    # call with an opened channel
                    t = (out / f'{fid}.tcl').read_text().replace('\np 1\n', '\np [open /dev/null r+]\n'); (out / f'{fid}.tcl').write_text(t)
                else:
                    emit(fid, 'C-chan-clear', 'clear', f'channel {kind}; {en} {sn}; loop {lname}', body)
for vi, variant in enumerate(['never', 'after', 'unsetbefore', 'otherproc']):
    for en, ev in EV.items():
        for sn in ['coro', 'list', 'incr']:
            lname = 'while-eof'
            if variant == 'never': body = PRE + ev + ' ' + SCRIPTS[sn] + '\n' + LOOPS[lname]
            elif variant == 'after': body = PRE + ev + ' ' + SCRIPTS[sn] + '\n' + LOOPS[lname] + '\nset s [open /dev/null r+]'
            elif variant == 'unsetbefore': body = PRE + 'set s [open /dev/null r+]\nunset s\n' + ev + ' ' + SCRIPTS[sn] + '\n' + LOOPS[lname]
            else: body = PRE + ev + ' ' + SCRIPTS[sn] + '\n' + LOOPS[lname]
            fid = nid('Y') + f'-{variant}-{en}-{sn}'
            extra = 'proc q {} {\nset s [open /dev/null r+]\n}\n' if variant == 'otherproc' else ''
            emit(fid, 'C-chan-warn', 'warn', f'channel var {variant}; {en} {sn}', body, extra_top=extra)

with (out / 'manifest.tsv').open('w') as f:
    for r in rows: f.write('\t'.join(r) + '\n')
from collections import Counter
print(len(rows), Counter(r[1] for r in rows))
