#!/usr/bin/env python3
"""Generate adversarial taint-through-alias fixtures for tcl-lsp #2823 / PR #3091 validation.

Every fixture is a runnable Tcl script.  The tainted value is a *payload* that, when it reaches
the sink, runs a harmless marker command which prints MARK.  The oracle (run.py oracle) runs each
fixture under tclsh8.4..9.1 and decides the real data-flow truth: MARK in stdout => the tainted
value reached the sink.  Expectations written here (exp) are only my prediction; scoring uses the
oracle.

Single sink per fixture; the sink line is flagged with <<SINK>> in the template and recorded.
"""
import json, os, sys, itertools, pathlib

OUT = pathlib.Path(__file__).resolve().parent.parent / 'fixtures'
FXDIR = str(OUT)

PRE = ['proc MARKCMD args {puts MARK; return 1}',
       'proc CLEANCMD {} {puts clean; return 1}',
       'proc 7 {} {puts MARK; return 1}',
       'namespace eval nq {}']

SINKS = {  # kind -> (template with {v}, payload-kind, expected diag code)
    'eval':      ('eval {v}', 'cmd', 'T100'),
    'uplevel':   ('uplevel #0 {v}', 'cmd', 'T100'),
    'subst':     ('subst {v}', 'sub', 'T100'),
    'expr':      ('expr {v}', 'sub', 'T100'),
    'interp':    ('interp eval {} {v}', 'cmd', 'T105'),
    'exec':      ('exec {v} >@ stdout', 'path_sh', 'T100'),
    'open':      ('close [open |{v} w]', 'path_sh', 'T100'),
    'source':    ('source {v}', 'path_tcl', 'T100'),
    'apply':     ('apply {v}', 'lambda', 'T100'),
    # not registered as taint sinks on direct flow (probed): kept to show they stay silent
    'after':     ('after 1 {v}; after 20; update', 'cmd', None),
    'trace':     ('trace add variable zz write {v}; set zz 1', 'cmd', None),
    'nseval':    ('namespace eval nsq {v}', 'cmd', None),
}
PAYLOAD = {'cmd': 'MARKCMD', 'sub': '[MARKCMD]', 'path_sh': FXDIR + '/mark.sh', 'path_tcl': FXDIR + '/mark.tcl',
           'lambda': '{} MARKCMD', 'num': '7'}

# --------------------------------------------------------------------------- sources
# (in-proc setup lines, expression, delivery)
SOURCES = {
    'gets':      ([], '[gets stdin]', 'stdin'),
    'read':      ([], '[read -nonewline stdin]', 'stdin'),
    'chan_gets': ([], '[chan gets stdin]', 'stdin'),
    'chan_read': ([], '[chan read -nonewline stdin]', 'stdin'),
    'argv_g':    (['global argv'], '[lindex $argv 0]', 'argv'),
    'argv_c':    ([], '[lindex $::argv 0]', 'argv'),
    'env_g':     (['global env'], '$env(FOO)', 'env'),
    'env_c':     ([], '$::env(FOO)', 'env'),
    'exec':      ([], '[exec echo MARKCMD]', 'none'),
}
TOP_SOURCES = {  # at top level (no global needed)
    'argv': ('[lindex $argv 0]', 'argv'), 'env': ('$env(FOO)', 'env'),
}

# --------------------------------------------------------------------------- writers
# name -> dict(init, write(v,S)->str, rd(name)->str, minver, kind)
def _w(init, write, rd=lambda n: '$' + n, minver='8.4', payload=None, src_fixed=None):
    return dict(init=init, write=write, rd=rd, minver=minver, payload=payload, src_fixed=src_fixed)
WRITERS = {
    'set':     _w('CLEANCMD', lambda v, S: f'set {v} {S}'),
    'append':  _w('{}',       lambda v, S: f'append {v} {S}'),
    'lappend': _w('{}',       lambda v, S: f'lappend {v} {S}'),
    'incr':    _w('0',        lambda v, S: f'incr {v} [string length {S}]' , payload='len'),  # replaced below
    'dictset': _w('[dict create]', lambda v, S: f'dict set {v} k {S}', rd=lambda n: f'[dict get ${n} k]', minver='8.5'),
    'gets':    _w('CLEANCMD', lambda v, S: f'gets stdin {v}', src_fixed='stdin'),
    'read':    _w('CLEANCMD', lambda v, S: f'set {v} [read -nonewline stdin]', src_fixed='stdin'),
    'regexp':  _w('CLEANCMD', lambda v, S: f'regexp {{.+}} {S} {v}'),
    'regsub':  _w('CLEANCMD', lambda v, S: f'regsub -- {{ZZZ}} {S} {{}} {v}'),
    'scan':    _w('CLEANCMD', lambda v, S: f'scan {S} %s {v}'),
    'binscan': _w('CLEANCMD', lambda v, S: f'binary scan {S} a* {v}'),
    'lassign': _w('CLEANCMD', lambda v, S: f'lassign [list {S}] {v}', minver='8.5'),
    'foreach': _w('CLEANCMD', lambda v, S: f'foreach {v} [list {S}] {{}}'),
}
# incr: real incr of a tainted amount.  payload is the digit string "7": incr x 7 from 0 => 7 => proc 7
WRITERS['incr'] = _w('0', lambda v, S: f'incr {v} {S}', payload='num')
CORE_WRITERS = ['set', 'append', 'lappend', 'incr', 'dictset', 'gets', 'read', 'regexp', 'regsub', 'scan', 'binscan', 'lassign', 'foreach']
SMALL_WRITERS = ['set', 'append', 'lappend', 'gets', 'dictset']

fixtures = []

class Fx:
    def __init__(self, name, cat, sink='eval', exp=True, minver='8.4', src='gets', note='', payload=None,
                 runs=None, tags=(), static_only=False, dialect=None, known=None, payload_lines=1):
        self.payload_lines = payload_lines
        self.name, self.cat, self.sink, self.exp, self.minver, self.src = name, cat, sink, exp, minver, src
        self.note, self.payload, self.runs, self.tags = note, payload, runs, list(tags)
        self.static_only, self.dialect, self.known = static_only, dialect, known
        self.lines = list(PRE)
        self.sink_line = None
    def add(self, text):
        for ln in text.strip('\n').split('\n'):
            if '<<SINK>>' in ln:
                ln = ln.replace('<<SINK>>', '').rstrip()
                assert self.sink_line is None, self.name
                self.lines.append(ln)
                self.sink_line = len(self.lines)
            else:
                self.lines.append(ln)
        return self
    def sinkcmd(self, v):
        return SINKS[self.sink][0].replace('{v}', v)

def mk(name, cat, **kw):
    f = Fx(name, cat, **kw)
    fixtures.append(f)
    return f

def vmax(a, b):
    key = lambda s: tuple(int(x) for x in s.split('.'))
    return a if key(a) >= key(b) else b

def src_for(wname, srcname='gets'):
    """returns (setup_lines, S-expression, delivery)"""
    w = WRITERS[wname]
    if w['src_fixed']:
        return [], '[gets stdin]', 'stdin'
    if srcname in SOURCES:
        return SOURCES[srcname]
    raise KeyError(srcname)

def body_proc(f, setup, lines, call='p'):
    ind = '\n'.join('    ' + l if l else l for l in lines)
    f.add('proc p {} {\n' + '\n'.join(('    ' + s) for s in setup) + ('\n' if setup else '') + ind + '\n}\n' + call)

# ============================================================================ GROUP A: core alias form x writer
def alias_block(form, wname, srcname='gets', sinkkind='eval', direction='fwd'):
    """Return (minver, lines, in_proc, payload_override) for alias `form`.
    fwd: write through alias spelling, sink reads the original.  rev: write original, sink reads alias."""
    w = WRITERS[wname]
    S = src_for(wname, srcname)[1]
    rd = w['rd']
    L = []
    mv = w['minver']
    if form == 'upvar0':
        a, b = 'y', 'x'           # alias, original
        L += [f'set x {w["init"]}', 'upvar 0 x y']
    elif form == 'upvar_hash0':   # upvar #0 x y in a proc, global x; reads through ::x
        a, b = 'y', '::x'
        L += [f'set ::x {w["init"]}', 'upvar #0 x y']
    elif form == 'global':        # global g ; ::g
        a, b = 'g', '::g'
        L += [f'set ::g {w["init"]}', 'global g']
    elif form == 'global_multi':
        a, b = 'g2', '::g2'
        L += [f'set ::g2 {w["init"]}', 'global g1 g2 g3']
    elif form == 'root':          # top-level only, x vs ::x
        a, b = 'x', '::x'
        L += [f'set x {w["init"]}']
    elif form == 'nsvar':         # in namespace proc: variable v / ::ns::v
        a, b = 'v', '::nsa::v'
        L += [f'set ::nsa::v {w["init"]}', 'variable v']
    elif form == 'nsupvar':
        a, b = 'a', '::nsb::v'
        mv = vmax(mv, '8.5')
        L += [f'set ::nsb::v {w["init"]}', 'namespace upvar ::nsb v a']
    elif form == 'upvar_multi':
        a, b = 'b', 'y'
        L += [f'set y {w["init"]}', 'upvar 0 x a y b']
    elif form == 'chain3':
        a, b = 'x3', 'x0'
        L += [f'set x0 {w["init"]}', 'upvar 0 x0 x1', 'upvar 0 x1 x2', 'upvar 0 x2 x3']
    elif form == 'upvar_level0_expand':
        a, b = 'y', 'x'
        L += [f'set x {w["init"]}', 'upvar 0 {*}{x y}']
        mv = vmax(mv, '8.5')
    elif form == 'dyn_target':
        a, b = 'y', 'x'
        L += [f'set x {w["init"]}', 'set n x', 'upvar 0 $n y']
    elif form == 'dyn_alias':
        a, b = 'y', 'x'
        L += [f'set x {w["init"]}', 'set n y', 'upvar 0 x $n']
    elif form == 'upvar_in_if':
        a, b = 'y', 'x'
        L += [f'set x {w["init"]}', 'if {1} {', '    upvar 0 x y', '}']
    elif form == 'upvar_cmdsub':
        a, b = 'y', 'x'
        L += [f'set x {w["init"]}', 'set r [upvar 0 x y]']
    elif form == 'upvar_catch':
        a, b = 'y', 'x'
        L += [f'set x {w["init"]}', 'catch {upvar 0 x y}']
    else:
        raise ValueError(form)
    if direction == 'fwd':
        wn, rn = a, b
    else:
        wn, rn = b, a
    # root: write via spelling `::x` / read `$x` or reverse
    L.append(w['write'](wn, S))
    return mv, L, rd(rn), form

def rd_wrap(w, n): return w['rd'](n)

def gen_group_a():
    # upvar 0 : all writers both directions
    for form in ['upvar0']:
        for wn in CORE_WRITERS:
            for d in ['fwd', 'rev']:
                w = WRITERS[wn]
                mv, L, rdx, _ = alias_block(form, wn, direction=d)
                f = mk(f'a-{form}-{wn}-{d}', 'A-alias-writer', minver=mv, payload=w['payload'])
                srcset = src_for(wn)[0]
                f.add('proc p {} {\n' + '\n'.join('    ' + l for l in srcset + L) + '\n    ' + f.sinkcmd(rdx) + ' <<SINK>>\n}\np')
    # other forms with small writer set and both directions
    for form in ['upvar_hash0', 'global', 'global_multi', 'nsvar', 'nsupvar', 'upvar_multi', 'chain3',
                 'upvar_level0_expand', 'upvar_in_if', 'upvar_cmdsub']:
        for wn in SMALL_WRITERS:
            for d in ['fwd', 'rev']:
                w = WRITERS[wn]
                mv, L, rdx, _ = alias_block(form, wn, direction=d)
                f = mk(f'a-{form}-{wn}-{d}', 'A-alias-writer', minver=mv, payload=w['payload'])
                if form in ('nsvar',):
                    f.add('namespace eval nsa {variable v}\nproc nsa::p {} {\n' + '\n'.join('    ' + l for l in L) + '\n    ' + f.sinkcmd(rdx) + ' <<SINK>>\n}\nnsa::p')
                elif form == 'nsupvar':
                    f.add('namespace eval nsb {variable v}\nproc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n    ' + f.sinkcmd(rdx) + ' <<SINK>>\n}\np')
                else:
                    f.add('proc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n    ' + f.sinkcmd(rdx) + ' <<SINK>>\n}\np')
    # dynamic names: documented residual (opaque), writer set only
    for form in ['dyn_target', 'dyn_alias', 'upvar_catch']:
        for d in ['fwd', 'rev']:
            mv, L, rdx, _ = alias_block(form, 'set', direction=d)
            f = mk(f'a-{form}-set-{d}', 'A-alias-writer', minver=mv,
                   known='3095-residual' if form != 'dyn_alias' else '3095-residual')
            f.add('proc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n    ' + f.sinkcmd(rdx) + ' <<SINK>>\n}\np')

# --------------------------------------------------------------------------- GROUP B: root-frame / top-level spellings
def gen_group_b():
    def top(name, lines, sinkexpr, exp=True, minver='8.4', note='', src='gets', payload=None, sink='eval', **kw):
        f = mk(name, 'B-toplevel', exp=exp, minver=minver, note=note, src=src, sink=sink, payload=payload, **kw)
        f.add('\n'.join(lines) + '\n' + f.sinkcmd(sinkexpr) + ' <<SINK>>')
        return f
    G = '[gets stdin]'
    top('b-root-x-write-colon', ['set x CLEANCMD', f'set ::x {G}'], '$x')
    top('b-root-colon-write-x', ['set ::x CLEANCMD', f'set x {G}'], '$::x')
    top('b-root-colon-colon', ['set x CLEANCMD', f'set ::x {G}'], '$::x')
    top('b-root-triple-colon-write', ['set x CLEANCMD', f'set :::x {G}'], '$x', note='":::x" spelling')
    top('b-root-triple-colon-read', ['set x CLEANCMD', f'set ::x {G}'], '${:::x}')
    top('b-root-lone-colon-distinct', ['set x CLEANCMD', f'set :x {G}'], '$x', exp=False, note='":x" is its own variable')
    top('b-root-lone-colon-read', ['set :x CLEANCMD', f'set ::x {G}'], '${:x}', exp=False)
    top('b-root-lone-colon-same', ['set :x CLEANCMD', f'set :x {G}'], '${:x}')
    top('b-root-lone-colon-vs-colon', ['set ::x CLEANCMD', f'set :x {G}'], '$::x', exp=False)
    top('b-root-ns-qualified', ['set ::nq::x CLEANCMD', f'set nq::x {G}'], '$::nq::x', note='relative ns::x at top == ::ns::x')
    top('b-root-ns-qualified-rev', ['set nq::x CLEANCMD', f'set ::nq::x {G}'], '$nq::x')
    top('b-root-ns-vs-root-distinct', ['set x CLEANCMD', f'set ::nq::x {G}'], '$::x', exp=False)
    top('b-root-ns-vs-root-distinct2', ['set ::nq::x CLEANCMD', f'set ::x {G}'], '$nq::x', exp=False)
    top('b-global-toplevel-noop', ['set x CLEANCMD', 'global x', f'set x {G}'], '$::x')
    top('b-global-toplevel-noop-rev', ['set x CLEANCMD', 'global x', f'set ::x {G}'], '$x')
    top('b-global-toplevel-multi', ['global a b c', f'set b {G}'], '$::b')
    top('b-global-toplevel-unrelated', ['global a b c', f'set b {G}', 'set ::a CLEANCMD'], '$::a', exp=False)
    top('b-upvar-hash0-toplevel', ['set x CLEANCMD', 'upvar #0 x y', f'set y {G}'], '$x')
    top('b-upvar-0-toplevel', ['set x CLEANCMD', 'upvar 0 x y', f'set y {G}'], '$x')
    top('b-upvar-0-toplevel-rev', ['set x CLEANCMD', 'upvar 0 x y', f'set x {G}'], '$y')
    top('b-upvar-0-toplevel-colon', ['set x CLEANCMD', 'upvar 0 ::x y', f'set y {G}'], '$x')
    top('b-upvar-0-toplevel-colon-read', ['set x CLEANCMD', 'upvar 0 x y', f'set y {G}'], '$::x')
    top('b-upvar-0-toplevel-ns-target', ['set ::nq::x CLEANCMD', 'upvar 0 ::nq::x y', f'set y {G}'], '$nq::x')
    top('b-upvar-0-toplevel-relns-target', ['set ::nq::x CLEANCMD', 'upvar 0 nq::x y', f'set y {G}'], '$::nq::x')
    top('b-namespace-upvar-abs', ['namespace eval nq {variable v CLEANCMD}', 'namespace upvar ::nq v a', f'set a {G}'], '$::nq::v', minver='8.5')
    top('b-namespace-upvar-rel-toplevel', ['namespace eval nq {variable v CLEANCMD}', 'namespace upvar nq v a', f'set a {G}'], '$::nq::v', minver='8.5')
    top('b-namespace-upvar-rev', ['namespace eval nq {variable v CLEANCMD}', 'namespace upvar ::nq v a', f'set ::nq::v {G}'], '$a', minver='8.5')
    top('b-namespace-upvar-unrelated', ['namespace eval nq {variable v CLEANCMD; variable w CLEANCMD}', 'namespace upvar ::nq w a', f'set a {G}'], '$::nq::v', minver='8.5', exp=False)
    top('b-variable-toplevel', ['set ::nq::v CLEANCMD', 'namespace eval nq {variable v}', f'set ::nq::v {G}'], '$nq::v')
    top('b-variable-in-nseval-write-abs-read', ['namespace eval nq {', '    variable v CLEANCMD', f'    set v {G}', '}'], '$::nq::v')
    top('b-variable-in-nseval-abs-write', ['namespace eval nq {', '    variable v CLEANCMD', f'    set ::nq::v {G}', '}'], '$nq::v')
    f = mk('b-nseval-sink-inside', 'B-toplevel')
    f.add('namespace eval nq {\n    variable v CLEANCMD\n    set ::nq::v [gets stdin]\n    eval $v <<SINK>>\n}')
    f = mk('b-nseval-sink-inside-rev', 'B-toplevel')
    f.add('namespace eval nq {\n    variable v CLEANCMD\n    set v [gets stdin]\n    eval $::nq::v <<SINK>>\n}')
    f = mk('b-nseval-relative-vs-abs-distinct', 'B-toplevel', exp=False)
    f.add('namespace eval nq {\n    variable v CLEANCMD\n    set ::v [gets stdin]\n    eval $v <<SINK>>\n}')
    f = mk('b-nseval-nested-rel', 'B-toplevel', note='a::b::x relative inside nested namespace')
    f.add('namespace eval nq {\n    namespace eval inner {variable v CLEANCMD}\n    set inner::v [gets stdin]\n    eval $::nq::inner::v <<SINK>>\n}')
    f = mk('b-nseval-nested-rel-distinct', 'B-toplevel', exp=False, note='inner::v inside nq is ::nq::inner::v, not ::inner::v')
    f.add('namespace eval inner {variable v CLEANCMD}\nnamespace eval nq {\n    namespace eval inner {variable v CLEANCMD}\n    set inner::v [gets stdin]\n    eval $::inner::v <<SINK>>\n}')
    # relative namespace upvar inside namespace eval
    f = mk('b-nsupvar-relative-inside-nseval', 'B-toplevel', minver='8.5')
    f.add('namespace eval nq {\n    namespace eval sub {variable v CLEANCMD}\n    namespace upvar sub v a\n    set a [gets stdin]\n    eval $::nq::sub::v <<SINK>>\n}')
    f = mk('b-nsupvar-relative-inside-nseval-distinct', 'B-toplevel', minver='8.5', exp=False)
    f.add('namespace eval sub {variable v CLEANCMD}\nnamespace eval nq {\n    namespace eval sub {variable v CLEANCMD}\n    namespace upvar sub v a\n    set a [gets stdin]\n    eval $::sub::v <<SINK>>\n}')
    f = mk('b-upvar-qualified-target-in-ns', 'B-toplevel', note='qualified upvar 0 target resolves in current namespace')
    f.add('namespace eval nq {\n    namespace eval sub {variable v CLEANCMD}\n    upvar 0 sub::v a\n    set a [gets stdin]\n    eval $::nq::sub::v <<SINK>>\n}')

# --------------------------------------------------------------------------- GROUP C: alias chains, depth sweep
def gen_group_c():
    for n in [2, 3, 5, 8, 10, 12, 16, 20, 32, 64]:
        for d in ['fwd', 'rev']:
            L = ['set x0 CLEANCMD'] + [f'upvar 0 x{i} x{i+1}' for i in range(n)]
            if d == 'fwd':
                L += [f'set x{n} [gets stdin]']; rdx = '$x0'
            else:
                L += ['set x0 [gets stdin]']; rdx = f'$x{n}'
            f = mk(f'c-chain-{n}-{d}', 'C-chain', tags=['perf'])
            f.add('proc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n    eval ' + rdx + ' <<SINK>>\n}\np')
    # chain mixing global / upvar #0 / upvar 0
    f = mk('c-chain-global-upvar', 'C-chain')
    f.add('proc p {} {\n    set ::g CLEANCMD\n    global g\n    upvar 0 g h\n    upvar 0 h i\n    set i [gets stdin]\n    eval $::g <<SINK>>\n}\np')
    f = mk('c-chain-global-upvar-rev', 'C-chain')
    f.add('proc p {} {\n    set ::g CLEANCMD\n    global g\n    upvar 0 g h\n    upvar 0 h i\n    set ::g [gets stdin]\n    eval $i <<SINK>>\n}\np')
    f = mk('c-chain-hash0-then-0', 'C-chain')
    f.add('proc p {} {\n    set ::g CLEANCMD\n    upvar #0 g h\n    upvar 0 h i\n    set i [gets stdin]\n    eval $::g <<SINK>>\n}\np')
    # chain where the middle link is broken by relink to a different cell
    f = mk('c-chain-middle-relinked', 'C-chain', exp=False, note='x1 relinked to z: write via x2 no longer reaches x0')
    f.add('proc p {} {\n    set x0 CLEANCMD\n    set z CLEANCMD\n    upvar 0 x0 x1\n    upvar 0 x1 x2\n    upvar 0 z x2\n    set x2 [gets stdin]\n    eval $x0 <<SINK>>\n}\np')
    f = mk('c-chain-relinked-reads-new', 'C-chain', note='x2 relinked to z: z is tainted')
    f.add('proc p {} {\n    set x0 CLEANCMD\n    set z CLEANCMD\n    upvar 0 x0 x2\n    upvar 0 z x2\n    set x2 [gets stdin]\n    eval $z <<SINK>>\n}\np')
    f = mk('c-two-aliases-same-target', 'C-chain', note='both aliases share the cell')
    f.add('proc p {} {\n    set x CLEANCMD\n    upvar 0 x a\n    upvar 0 x b\n    set a [gets stdin]\n    eval $b <<SINK>>\n}\np')
    f = mk('c-two-aliases-different-target', 'C-chain', exp=False)
    f.add('proc p {} {\n    set x CLEANCMD\n    set z CLEANCMD\n    upvar 0 x a\n    upvar 0 z b\n    set a [gets stdin]\n    eval $b <<SINK>>\n}\np')

# --------------------------------------------------------------------------- GROUP D: arrays
def gen_group_d():
    for wn in ['set', 'append', 'gets', 'lappend']:
        w = WRITERS[wn]
        S = '[gets stdin]'
        init = w['init']
        def mkd(name, lines, rd, exp=True, note=''):
            f = mk(f'd-arr-{wn}-{name}', 'D-array', exp=exp, note=note)
            f.add('proc p {} {\n' + '\n'.join('    ' + l for l in lines) + '\n    eval ' + rd + ' <<SINK>>\n}\np')
        mkd('elem-fwd', [f'set a(k) {init}', 'upvar 0 a(k) y', w['write']('y', S)], '$a(k)')
        mkd('elem-rev', [f'set a(k) {init}', 'upvar 0 a(k) y', w['write']('a(k)', S)], '$y')
        mkd('whole-fwd', [f'set a(k) {init}', 'upvar 0 a b', w['write']('b(k)', S)], '$a(k)')
        mkd('whole-rev', [f'set a(k) {init}', 'upvar 0 a b', w['write']('a(k)', S)], '$b(k)')
        mkd('var-key-fwd', [f'set k key', f'set a($k) {init}', 'upvar 0 a b', w['write']('b($k)', S)], '$a($k)')
        mkd('var-key-elem-alias', [f'set k key', f'set a($k) {init}', 'upvar 0 a($k) y', w['write']('y', S)], '$a($k)')
        mkd('other-elem', [f'set a(k) {init}', f'set a(j) {init}', 'upvar 0 a b', w['write']('b(j)', S)], '$a(k)', exp=False,
            note='write to element j, sink reads element k: distinct cells')
        mkd('other-elem-alias', [f'set a(k) {init}', f'set a(j) {init}', 'upvar 0 a(j) y', w['write']('y', S)], '$a(k)', exp=False)
        mkd('wrong-array', [f'set a(k) {init}', f'set c(k) {init}', 'upvar 0 c b', w['write']('b(k)', S)], '$a(k)', exp=False)
    f = mk('d-arr-array-set', 'D-array')
    f.add('proc p {} {\n    set a(k) CLEANCMD\n    upvar 0 a b\n    array set b [list k [gets stdin]]\n    eval $a(k) <<SINK>>\n}\np')
    f = mk('d-arr-global-array', 'D-array')
    f.add('proc p {} {\n    set ::a(k) CLEANCMD\n    global a\n    set a(k) [gets stdin]\n    eval $::a(k) <<SINK>>\n}\np')
    f = mk('d-arr-global-array-rev', 'D-array')
    f.add('proc p {} {\n    set ::a(k) CLEANCMD\n    global a\n    set ::a(k) [gets stdin]\n    eval $a(k) <<SINK>>\n}\np')
    f = mk('d-arr-root', 'D-array')
    f.add('set a(k) CLEANCMD\nset ::a(k) [gets stdin]\neval $a(k) <<SINK>>')
    f = mk('d-arr-root-other-elem', 'D-array', exp=False)
    f.add('set a(k) CLEANCMD\nset ::a(j) [gets stdin]\neval $a(k) <<SINK>>')
    f = mk('d-arr-ns', 'D-array')
    f.add('namespace eval nq {variable a; set a(k) CLEANCMD}\nset ::nq::a(k) [gets stdin]\neval $nq::a(k) <<SINK>>')
    f = mk('d-arr-dict-through-alias', 'D-array', minver='8.5', note='dict get on array-elem alias')
    f.add('proc p {} {\n    set a(k) [dict create k CLEANCMD]\n    upvar 0 a(k) y\n    dict set y k [gets stdin]\n    eval [dict get $a(k) k] <<SINK>>\n}\np')

# --------------------------------------------------------------------------- GROUP E: sinks sweep
def gen_group_e():
    for sk, (tmpl, pk, code) in SINKS.items():
        mv = '8.5' if sk == 'apply' else '8.4'
        for form, (setup, wn, rn, inproc) in {
            'upvar0': (['set x CLEANCMD', 'upvar 0 x y'], 'y', 'x', True),
            'global': (['set ::g CLEANCMD', 'global g'], 'g', '::g', True),
            'root':   (['set x CLEANCMD'], '::x', 'x', False),
            'direct': (['set x CLEANCMD'], 'x', 'x', True),
        }.items():
            f = mk(f'e-sink-{sk}-{form}', 'E-sink', sink=sk, minver=mv, exp=bool(code))
            L = setup + [f'set {wn} [gets stdin]', f.sinkcmd('$' + rn) + ' <<SINK>>']
            if inproc:
                f.add('proc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n}\np')
            else:
                f.add('\n'.join(L))

# --------------------------------------------------------------------------- GROUP F: sources sweep
def gen_group_f():
    for sn in SOURCES:
        mv = '8.5' if sn.startswith('chan') else '8.4'
        for form in ['upvar0', 'global', 'direct']:
            setup_src, S, delivery = SOURCES[sn]
            base = {'upvar0': (['set x CLEANCMD', 'upvar 0 x y'], 'y', 'x'),
                    'global': (['set ::g CLEANCMD', 'global g'], 'g', '::g'),
                    'direct': (['set x CLEANCMD'], 'x', 'x')}[form]
            f = mk(f'f-src-{sn}-{form}', 'F-source', src=sn, minver=mv)
            L = setup_src + base[0] + [f'set {base[1]} {S}', f'eval ${base[2]} <<SINK>>']
            f.add('proc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n}\np')
    # top-level sources (argv/env) with root spelling
    for sn, (S, delivery) in TOP_SOURCES.items():
        f = mk(f'f-src-{sn}-top-root', 'F-source', src=sn)
        f.add(f'set x CLEANCMD\nset ::x {S}\neval $x <<SINK>>')
        f = mk(f'f-src-{sn}-top-root-rev', 'F-source', src=sn)
        f.add(f'set ::x CLEANCMD\nset x {S}\neval $::x <<SINK>>')
        f = mk(f'f-src-{sn}-top-via-alias', 'F-source', src=sn)
        f.add(f'set x CLEANCMD\nupvar 0 x y\nset y {S}\neval $x <<SINK>>')
    # socket source: not executable (no listener); static-only, truth by data flow
    f = mk('f-src-socket-upvar0', 'F-source', src='socket', static_only=True,
           note='no oracle: socket read; flow identical to gets by construction')
    f.add('proc p {} {\n    set s [socket localhost 9]\n    set x CLEANCMD\n    upvar 0 x y\n    set y [gets $s]\n    eval $x <<SINK>>\n}\n')
    f = mk('f-src-socket-read-global', 'F-source', src='socket', static_only=True)
    f.add('proc p {} {\n    set s [socket localhost 9]\n    set ::g CLEANCMD\n    global g\n    set g [read $s]\n    eval $::g <<SINK>>\n}\n')
    f = mk('f-src-socket-direct', 'F-source', src='socket', static_only=True)
    f.add('proc p {} {\n    set s [socket localhost 9]\n    set x CLEANCMD\n    set x [gets $s]\n    eval $x <<SINK>>\n}\n')
    # gets var-form with fileevent-style callback is out of scope.

# --------------------------------------------------------------------------- GROUP G: controls
def gen_group_g():
    def ctl(name, body, exp=False, note='', known=None, minver='8.4', runs=None, **kw):
        f = mk(f'g-{name}', 'G-control' if not exp else 'G-tp', exp=exp, note=note, known=known, minver=minver, runs=runs, **kw)
        f.add(body)
        return f
    P = lambda L: 'proc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n}\np'
    # --- must NOT warn
    ctl('untainted-write', P(['set x CLEANCMD', 'upvar 0 x y', 'set y CLEANCMD', 'eval $x <<SINK>>']))
    ctl('untainted-write-global', P(['set ::g CLEANCMD', 'global g', 'set g CLEANCMD', 'eval $::g <<SINK>>']))
    ctl('untainted-write-root', 'set x CLEANCMD\nset ::x CLEANCMD\neval $x <<SINK>>')
    ctl('tainted-unrelated-var', P(['set x CLEANCMD', 'upvar 0 x y', 'set z [gets stdin]', 'set y CLEANCMD', 'eval $x <<SINK>>']))
    ctl('same-spelling-overwrite-alias', P(['set x CLEANCMD', 'upvar 0 x y', 'set y [gets stdin]', 'set y CLEANCMD', 'eval $x <<SINK>>']),
        note='tainted via alias, overwritten via the same alias spelling')
    ctl('same-spelling-overwrite-orig', P(['set x CLEANCMD', 'upvar 0 x y', 'set x [gets stdin]', 'set x CLEANCMD', 'eval $y <<SINK>>']))
    ctl('clean-overwrite-other-spelling', P(['upvar 0 x y', 'set y [gets stdin]', 'set x CLEANCMD', 'eval $y <<SINK>>']),
        known='3095', note='#3095 / C277')
    ctl('clean-overwrite-other-spelling2', P(['set x CLEANCMD', 'upvar 0 x y', 'set y [gets stdin]', 'set x CLEANCMD', 'eval $x <<SINK>>']), known='3095')
    ctl('clean-overwrite-global', P(['global g', 'set g [gets stdin]', 'set ::g CLEANCMD', 'eval $g <<SINK>>']), known='3095')
    ctl('clean-overwrite-global-rev', P(['global g', 'set ::g [gets stdin]', 'set g CLEANCMD', 'eval $::g <<SINK>>']), known='3095')
    ctl('clean-overwrite-root', 'set x CLEANCMD\nset ::x [gets stdin]\nset x CLEANCMD\neval $::x <<SINK>>', known='3095')
    ctl('clean-overwrite-root2', 'set x CLEANCMD\nset x [gets stdin]\nset ::x CLEANCMD\neval $x <<SINK>>', known='3095')
    ctl('clean-overwrite-chain', P(['set x CLEANCMD', 'upvar 0 x a', 'upvar 0 a b', 'set b [gets stdin]', 'set x CLEANCMD', 'eval $b <<SINK>>']), known='3095')
    ctl('unrelated-cell', P(['set x CLEANCMD', 'set z CLEANCMD', 'upvar 0 z y', 'set y [gets stdin]', 'eval $x <<SINK>>']))
    ctl('unrelated-cell-global', P(['set ::g CLEANCMD', 'set ::h CLEANCMD', 'global h', 'set h [gets stdin]', 'eval $::g <<SINK>>']))
    ctl('unrelated-cell-global-multi', P(['set ::a CLEANCMD', 'set ::b CLEANCMD', 'global a b', 'set b [gets stdin]', 'eval $a <<SINK>>']))
    ctl('unrelated-cell-root', 'set x CLEANCMD\nset y CLEANCMD\nset ::y [gets stdin]\neval $x <<SINK>>')
    ctl('unrelated-cell-nsupvar', 'namespace eval nq {variable v CLEANCMD; variable w CLEANCMD}\nproc p {} {\n    namespace upvar ::nq w a\n    set a [gets stdin]\n    eval $::nq::v <<SINK>>\n}\np', minver='8.5')
    ctl('read-before-write', P(['set x CLEANCMD', 'upvar 0 x y', 'eval $x <<SINK>>', 'set y [gets stdin]']))
    ctl('read-before-write-global', P(['set ::g CLEANCMD', 'global g', 'eval $::g <<SINK>>', 'set g [gets stdin]']))
    ctl('read-before-write-root', 'set x CLEANCMD\neval $x <<SINK>>\nset ::x [gets stdin]')
    ctl('read-before-write-alias-read', P(['set x CLEANCMD', 'upvar 0 x y', 'eval $y <<SINK>>', 'set x [gets stdin]']))
    ctl('link-after-sink', P(['set x CLEANCMD', 'eval $x <<SINK>>', 'upvar 0 x y', 'set y [gets stdin]']))
    ctl('link-after-sink-global', P(['set ::g CLEANCMD', 'eval $::g <<SINK>>', 'global g', 'set g [gets stdin]']))
    ctl('write-to-pre-link-local', P(['set x CLEANCMD', 'set y [gets stdin]', 'unset y', 'upvar 0 x y', 'eval $x <<SINK>>']),
        note='y written before linking; the link makes y a fresh alias')
    ctl('link-after-write-local-is-other-cell', P(['set x CLEANCMD', 'set y [gets stdin]', 'unset y', 'upvar 0 x y', 'eval $y <<SINK>>']))
    ctl('different-frame-local', 'proc q {} {\n    upvar 0 x y\n    set y [gets stdin]\n}\nproc p {} {\n    set x CLEANCMD\n    q\n    eval $x <<SINK>>\n}\np')
    ctl('different-frame-global-vs-local', 'proc p {} {\n    set x CLEANCMD\n    set ::x [gets stdin]\n    eval $x <<SINK>>\n}\np',
        note='local x vs global ::x in a proc are different cells')
    ctl('different-frame-global-vs-local2', 'proc p {} {\n    set ::x CLEANCMD\n    set x [gets stdin]\n    eval $::x <<SINK>>\n}\np')
    ctl('proc-local-not-global', 'set x CLEANCMD\nproc p {} {\n    set x [gets stdin]\n}\np\neval $x <<SINK>>')
    ctl('upvar0-target-other-proc-local', 'proc q {} {\n    set x CLEANCMD\n    upvar 0 x y\n    set y [gets stdin]\n}\nproc p {} {\n    set x CLEANCMD\n    q\n    eval $x <<SINK>>\n}\np')
    ctl('global-not-declared', P(['set ::g CLEANCMD', 'set g [gets stdin]', 'eval $::g <<SINK>>']))
    ctl('global-declared-other-name', P(['set ::g CLEANCMD', 'set ::h CLEANCMD', 'global h', 'set h [gets stdin]', 'eval $::g <<SINK>>']))
    ctl('retarget-away', P(['set x CLEANCMD', 'set z CLEANCMD', 'upvar 0 x a', 'upvar 0 z a', 'set a [gets stdin]', 'eval $x <<SINK>>']),
        note='a retargeted to z before the write')
    ctl('alias-bound-after-write-to-other', P(['set x CLEANCMD', 'upvar 0 x y', 'set z [gets stdin]', 'upvar 0 z y2', 'eval $x <<SINK>>']))
    ctl('arr-other-elem', P(['set a(k) CLEANCMD', 'set a(j) CLEANCMD', 'upvar 0 a b', 'set b(j) [gets stdin]', 'eval $a(k) <<SINK>>']))
    ctl('dead-link-if0', P(['set x CLEANCMD', 'set y CLEANCMD', 'if {0} {upvar 0 x y}', 'set y [gets stdin]', 'eval $x <<SINK>>']))
    ctl('dead-link-after-return', P(['set x CLEANCMD', 'set y CLEANCMD', 'set y [gets stdin]', 'return', 'upvar 0 x y', 'eval $x <<SINK>>']))
    ctl('nested-ns-var-distinct', 'namespace eval a {variable v CLEANCMD}\nnamespace eval b {variable v CLEANCMD}\nset ::b::v [gets stdin]\neval $::a::v <<SINK>>')
    ctl('interp-separate', 'interp create ii\nii eval {set x [gets stdin]}\nset x CLEANCMD\neval $x <<SINK>>',
        note='write happens in a different interpreter')
    ctl('braced-eval-literal', P(['set x CLEANCMD', 'upvar 0 x y', 'set y [gets stdin]', 'eval {puts clean} <<SINK>>']))
    ctl('regsub-strip-sanitise', P(['set x CLEANCMD', 'upvar 0 x y', 'set y [gets stdin]', 'regsub -all {[^0-9]} $x {} x', 'eval $x <<SINK>>']),
        note='payload letters stripped to empty; no analyser sanitiser for this (probed on direct flow)', known='older-no-sanitiser')
    ctl('scan-int-sanitise', P(['set x CLEANCMD', 'upvar 0 x y', 'set y [gets stdin]', 'set n CLEANCMD', 'scan $x %d n', 'eval $n <<SINK>>']),
        note='n stays 0; value reaching sink is const 0')
    # --- must warn (tricky TPs)
    ctl('retarget-keeps-x', P(['set x [gets stdin]', 'set z CLEANCMD', 'upvar 0 x a', 'upvar 0 z a', 'set z CLEANCMD', 'eval $x <<SINK>>']), exp=True,
        note='review 1: relink does not link x to z')
    ctl('write-before-link-no-kill', P(['set x [gets stdin]', 'set a CLEANCMD', 'unset a', 'upvar 0 x a', 'eval $x <<SINK>>']), exp=True, note='review: write+unset before link')
    ctl('variable-initialiser-write', 'set ::x CLEANCMD\nvariable x [gets stdin]\neval $x <<SINK>>', exp=True, note='review: variable x v writes a value')
    ctl('dynamic-link-target-weakens-kill', 'proc p {target} {\n    set x CLEANCMD\n    upvar 0 x a\n    upvar 0 $target a\n    set a [gets stdin]\n    set x CLEANCMD\n    eval $a <<SINK>>\n}\np y', exp=True,
        note='review: dynamic retarget; a is y, x untouched')
    ctl('retarget-expand', 'proc p {pair} {\n    set x CLEANCMD\n    upvar 0 x a\n    upvar 0 {*}$pair\n    set a [gets stdin]\n    set x CLEANCMD\n    eval $a <<SINK>>\n}\np {y a}', exp=True, minver='8.5',
        note='review: {*} retarget')
    ctl('shadowed-upvar', 'proc upvar args {}\nproc p {} {\n    set x [gets stdin]\n    upvar 0 x y\n    set y CLEANCMD\n    eval $x <<SINK>>\n}\np', exp=True,
        known='3091-deferred-shadow', note='known deferred (#2953 realm fact): user-defined upvar')
    ctl('shadowed-global', 'proc global args {}\nproc p {} {\n    set ::g [gets stdin]\n    global g\n    set g CLEANCMD\n    eval $::g <<SINK>>\n}\np', exp=True,
        known='3091-deferred-shadow')
    ctl('shadowed-set', 'proc p {} {\n    set x CLEANCMD\n    upvar 0 x y\n    set y [gets stdin]\n    eval $x <<SINK>>\n}\nrename set set_orig\nproc set {args} {uplevel 1 [list set_orig {*}$args]}\np', exp=True, minver='8.5',
        known='older-shadow')
    ctl('catch-wrapped-link', P(['set x [gets stdin]', 'set y CLEANCMD', 'catch {upvar 0 x y}', 'set y CLEANCMD', 'eval $x <<SINK>>']), exp=True,
        known='3095-residual', note='link may or may not run: runs, so y overwrites x')
    ctl('catch-wrapped-link-fails', P(['set x [gets stdin]', 'catch {upvar 0 nosuch# y}', 'eval $x <<SINK>>']), exp=True)
    ctl('overwrite-in-untaken-branch', P(['set x CLEANCMD', 'upvar 0 x y', 'set y [gets stdin]', 'if {$::env(BR)} {set x CLEANCMD}', 'eval $x <<SINK>>']), exp=True,
        runs=[{'BR': '0'}, {'BR': '1'}], note='conditional clean overwrite: some path still tainted')
    ctl('overwrite-cond-always-taken', P(['set x CLEANCMD', 'upvar 0 x y', 'set y [gets stdin]', 'if {1} {set x CLEANCMD}', 'eval $x <<SINK>>']), known='3095', note='SCCP-always overwrite')
    ctl('link-in-branch-may-alias', P(['set x CLEANCMD', 'set z CLEANCMD', 'if {$::env(BR)} {upvar 0 x y} else {upvar 0 z y}', 'set y [gets stdin]', 'eval $x <<SINK>>']), exp=True,
        runs=[{'BR': '0'}, {'BR': '1'}], note='may-alias')
    ctl('link-in-branch-may-alias-other', P(['set x CLEANCMD', 'set z CLEANCMD', 'if {$::env(BR)} {upvar 0 x y} else {upvar 0 z y}', 'set y [gets stdin]', 'eval $z <<SINK>>']), exp=True,
        runs=[{'BR': '0'}, {'BR': '1'}])
    ctl('link-in-loop', P(['set x CLEANCMD', 'foreach i {1 2} {', '    upvar 0 x y', '    set y [gets stdin]', '}', 'eval $x <<SINK>>']), exp=True, note='two stdin lines',
        payload_lines=2)
    ctl('write-in-loop-read-after', P(['set x CLEANCMD', 'upvar 0 x y', 'foreach i {1 2} {', '    set y [gets stdin]', '}', 'eval $x <<SINK>>']), exp=True, payload_lines=2)
    ctl('write-in-loop-read-in-loop', P(['set x CLEANCMD', 'upvar 0 x y', 'foreach i {1 2} {', '    eval $x <<SINK>>', '    set y [gets stdin]', '}']), exp=True,
        payload_lines=2, note='loop-carried: tainted on 2nd iteration')
    ctl('while-loop-alias', P(['set x CLEANCMD', 'set i 0', 'while {$i < 2} {', '    upvar 0 x y', '    set y [gets stdin]', '    incr i', '}', 'eval $x <<SINK>>']), exp=True, payload_lines=2)
    ctl('write-through-uplevel', P(['set x CLEANCMD', 'uplevel 0 {set x [gets stdin]}', 'eval $x <<SINK>>']), exp=True)
    ctl('write-through-uplevel-global', P(['set ::x CLEANCMD', 'uplevel #0 {set x [gets stdin]}', 'eval $::x <<SINK>>']), exp=True)
    ctl('write-through-uplevel-alias', P(['set ::x CLEANCMD', 'global x', 'uplevel #0 {set x [gets stdin]}', 'eval $x <<SINK>>']), exp=True)
    ctl('set-via-subst-link', P(['set x CLEANCMD', 'set r "[upvar 0 x y]"', 'set y [gets stdin]', 'eval $x <<SINK>>']), exp=True)
    ctl('interp-alias-set-top', 'set x CLEANCMD\ninterp alias {} sx {} set x\nsx [gets stdin]\neval $x <<SINK>>', exp=True, note='interp alias to set: no analyser support expected')
    ctl('interp-alias-set-proc', 'proc p {} {\n    set x CLEANCMD\n    interp alias {} sx {} set x\n    sx [gets stdin]\n    eval $x <<SINK>>\n}\np', exp=True)
    ctl('interp-alias-upvar', 'proc p {} {\n    set x CLEANCMD\n    interp alias {} ux {} upvar 0 x\n    ux y\n    set y [gets stdin]\n    eval $x <<SINK>>\n}\np', exp=True)
    ctl('proc-arg-passed-by-name-upvar', 'proc w {name} {\n    upvar 1 $name v\n    set v [gets stdin]\n}\nproc p {} {\n    set x CLEANCMD\n    w x\n    eval $x <<SINK>>\n}\np', exp=True, note='classic out-param idiom')
    ctl('trace-write', 'proc t {args} {set ::x [gets stdin]}\nset x CLEANCMD\ntrace add variable y write t\nset y 1\neval $x <<SINK>>', exp=True, minver='8.4', note='write from trace callback')
    ctl('foreach-multi-var-alias', P(['set x CLEANCMD', 'upvar 0 x y', 'foreach {a y} [list a [gets stdin]] {}', 'eval $x <<SINK>>']), exp=True)
    ctl('global-via-variable-top', 'variable x CLEANCMD\nset ::x [gets stdin]\neval $x <<SINK>>', exp=True)
    ctl('upvar-level1-in-top', 'set x CLEANCMD\nproc p {} {\n    upvar 1 x y\n    set y [gets stdin]\n}\np\neval $x <<SINK>>', exp=True, note='cross-proc via upvar 1')
    ctl('upvar-hash0-cross', 'set x CLEANCMD\nproc p {} {\n    upvar #0 x y\n    set y [gets stdin]\n}\np\neval $x <<SINK>>', exp=True)
    ctl('global-cross', 'set x CLEANCMD\nproc p {} {\n    global x\n    set x [gets stdin]\n}\np\neval $x <<SINK>>', exp=True)

# --------------------------------------------------------------------------- GROUP H: cross-proc
def gen_group_h():
    def cp(name, body, exp=True, note='', minver='8.4', **kw):
        f = mk(f'h-{name}', 'H-crossproc', exp=exp, note=note, minver=minver, **kw)
        f.add(body)
    cp('helper-upvar1-write', 'proc h {} {\n    upvar 1 v w\n    set w [gets stdin]\n}\nproc p {} {\n    set v CLEANCMD\n    h\n    eval $v <<SINK>>\n}\np')
    cp('helper-upvar1-write-byname', 'proc h {n} {\n    upvar 1 $n w\n    set w [gets stdin]\n}\nproc p {} {\n    set v CLEANCMD\n    h v\n    eval $v <<SINK>>\n}\np')
    cp('caller-writes-helper-sinks', 'proc h {} {\n    upvar 1 v w\n    eval $w <<SINK>>\n}\nproc p {} {\n    set v [gets stdin]\n    h\n}\np')
    cp('caller-writes-helper-sinks-byname', 'proc h {n} {\n    upvar 1 $n w\n    eval $w <<SINK>>\n}\nproc p {} {\n    set v [gets stdin]\n    h v\n}\np')
    cp('caller-clean-helper-sinks', 'proc h {} {\n    upvar 1 v w\n    eval $w <<SINK>>\n}\nproc p {} {\n    set v CLEANCMD\n    h\n}\np', exp=False)
    cp('helper-clean-write-caller-sinks', 'proc h {} {\n    upvar 1 v w\n    set w CLEANCMD\n}\nproc p {} {\n    set v [gets stdin]\n    h\n    eval $v <<SINK>>\n}\np', exp=False,
       note='helper overwrites tainted caller var with a constant')
    cp('helper-global-write-top-sink', 'set g CLEANCMD\nproc h {} {\n    global g\n    set g [gets stdin]\n}\nh\neval $g <<SINK>>')
    cp('helper-global-write-top-sink-colon', 'set g CLEANCMD\nproc h {} {\n    set ::g [gets stdin]\n}\nh\neval $g <<SINK>>')
    cp('helper-global-write-proc-sink', 'set g CLEANCMD\nproc h {} {\n    set ::g [gets stdin]\n}\nproc p {} {\n    global g\n    h\n    eval $g <<SINK>>\n}\np')
    cp('helper-global-write-proc-sink-colon', 'set g CLEANCMD\nproc h {} {\n    global g\n    set g [gets stdin]\n}\nproc p {} {\n    h\n    eval $::g <<SINK>>\n}\np')
    cp('top-writes-helper-sinks-global', 'set g [gets stdin]\nproc h {} {\n    global g\n    eval $g <<SINK>>\n}\nh')
    cp('top-writes-helper-sinks-colon', 'set g [gets stdin]\nproc h {} {\n    eval $::g <<SINK>>\n}\nh')
    cp('top-clean-helper-sinks-global', 'set g CLEANCMD\nproc h {} {\n    global g\n    eval $g <<SINK>>\n}\nh', exp=False)
    cp('helper-ns-var', 'namespace eval nq {variable v CLEANCMD}\nproc nq::h {} {\n    variable v\n    set v [gets stdin]\n}\nnq::h\neval $nq::v <<SINK>>')
    cp('helper-ns-var-sink-inside', 'namespace eval nq {variable v CLEANCMD}\nproc nq::h {} {\n    variable v\n    eval $v <<SINK>>\n}\nset ::nq::v [gets stdin]\nnq::h')
    cp('upvar2-two-levels', 'proc h2 {} {\n    upvar 2 v w\n    set w [gets stdin]\n}\nproc h1 {} {\n    h2\n}\nproc p {} {\n    set v CLEANCMD\n    h1\n    eval $v <<SINK>>\n}\np')
    cp('upvar-chain-through-callee', 'proc h2 {} {\n    upvar 1 w z\n    set z [gets stdin]\n}\nproc h1 {} {\n    upvar 1 v w\n    h2\n}\nproc p {} {\n    set v CLEANCMD\n    h1\n    eval $v <<SINK>>\n}\np')
    f = mk('h-uplevel-body-sink', 'H-crossproc')
    f.add('proc p {} {\n    set v [gets stdin]\n    upvar 0 v w\n    uplevel 0 {eval $w} <<SINK>>\n}\np')
    f = mk('h-uplevel-body-sink-clean', 'H-crossproc', exp=False)
    f.add('proc p {} {\n    set v CLEANCMD\n    set z [gets stdin]\n    upvar 0 z q\n    uplevel 0 {eval $v} <<SINK>>\n}\np')
    cp('apply-lambda-upvar', 'proc p {} {\n    set v CLEANCMD\n    apply {{} {upvar 1 v w; set w [gets stdin]}}\n    eval $v <<SINK>>\n}\np', minver='8.5')

# --------------------------------------------------------------------------- GROUP I: performance / scale
def gen_group_i():
    def perf(name, text, exp=True, **kw):
        f = mk(f'i-{name}', 'I-perf', exp=exp, tags=['perf'], **kw)
        f.add(text)
    for n in [10, 40, 100, 200]:
        L = ['set x0 CLEANCMD'] + [f'upvar 0 x{i} x{i+1}' for i in range(n)] + [f'set x{n} [gets stdin]', 'eval $x0 <<SINK>>']
        perf(f'chain-{n}-proc', 'proc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n}\np')
    for n in [50, 200, 600]:
        L = [f'set v{i} CLEANCMD' for i in range(n)] + [f'upvar 0 v{i} a{i}' for i in range(n)] + [f'set a{n//2} [gets stdin]', f'eval $v{n//2} <<SINK>>']
        perf(f'wide-{n}', 'proc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n}\np')
    for n in [50, 200, 600]:
        L = [f'set ::v{i} CLEANCMD' for i in range(n)] + [f'global v{i}' for i in range(n)] + [f'set v{n-1} [gets stdin]', f'eval $::v{n-1} <<SINK>>']
        perf(f'wide-global-{n}', 'proc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n}\np')
    for n in [6, 12, 20, 28]:
        L = ['set x CLEANCMD', 'set z CLEANCMD']
        for i in range(n):
            L += [f'if {{$::env(BR{i%3})}} {{upvar 0 x y{i}}} else {{upvar 0 z y{i}}}', f'set y{i} CLEANCMD']
        L += ['set y0 [gets stdin]', 'eval $x <<SINK>>']
        perf(f'diamonds-{n}', 'proc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n}\np', note='may-alias joins', runs=[{'BR0': '1', 'BR1': '1', 'BR2': '1'}])
    for n in [3, 6, 10]:
        L = ['set x CLEANCMD', 'upvar 0 x y']
        pre = ''
        for i in range(n):
            L.append('    ' * i + f'foreach i{i} {{1 2}} {{')
        L.append('    ' * n + 'set y [gets stdin]')
        for i in reversed(range(n)):
            L.append('    ' * i + '}')
        L.append('eval $x <<SINK>>')
        perf(f'loops-{n}', 'proc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n}\np', payload_lines=2 ** n if n <= 6 else 1024)
    for n in [100, 400, 1500]:
        L = ['set x CLEANCMD', 'upvar 0 x y'] + [f'set y{i} $y' for i in range(n)] + ['set y [gets stdin]', 'eval $x <<SINK>>']
        perf(f'readers-{n}', 'proc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n}\np')
    for n in [100, 400, 1000]:
        L = ['set x CLEANCMD'] + [f'upvar 0 x a{i}' for i in range(n)] + [f'set a{i} CLEANCMD' for i in range(n)] + ['set a3 [gets stdin]', 'eval $x <<SINK>>']
        perf(f'many-aliases-one-cell-{n}', 'proc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n}\np')
    for n in [100, 500, 2000]:
        L = ['set x CLEANCMD', 'upvar 0 x y'] + [f'if {{$::env(BR0)}} {{set y c{i}}}' for i in range(n)] + ['set y [gets stdin]', 'eval $x <<SINK>>']
        perf(f'branches-{n}', 'proc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n}\np')
    # top-level big root-frame script
    for n in [300, 1500]:
        L = [f'set x{i} CLEANCMD' for i in range(n)] + [f'set ::x{i} [string length $x{i}]' for i in range(n)] + ['set ::x0 [gets stdin]', 'eval $x0 <<SINK>>']
        perf(f'root-many-{n}', '\n'.join(L))
    # array-heavy
    L = [f'set a({i}) CLEANCMD' for i in range(300)] + ['upvar 0 a b'] + [f'set b({i}) CLEANCMD' for i in range(300)] + ['set b(5) [gets stdin]', 'eval $a(5) <<SINK>>']
    perf('array-300', 'proc p {} {\n' + '\n'.join('    ' + l for l in L) + '\n}\np')


# --------------------------------------------------------------------------- GROUP K: new-FP hunters and hidden links
def gen_group_k():
    def k(name, body, exp=False, note='', runs=None, minver='8.4', known=None, **kw):
        f = mk(f'k-{name}', 'K-fp-hunt' if not exp else 'K-fn-hunt', exp=exp, note=note, runs=runs, minver=minver, known=known, **kw)
        f.add(body)
    P = lambda L, args='': 'proc p {' + args + '} {\n' + '\n'.join('    ' + l for l in L) + '\n}'
    BR = [{'BR': '0'}, {'BR': '1'}]
    # --- flow sensitivity: taint only on a path that does not reach the sink
    k('branch-write-other-arm-sink', P(['set x CLEANCMD', 'if {$::env(BR)} {', '    upvar 0 x y', '    set y [gets stdin]', '} else {', '    eval $x <<SINK>>', '}']) + '\np', runs=BR)
    k('branch-link-in-then-sink-after-else', P(['set x CLEANCMD', 'if {$::env(BR)} {', '    upvar 0 x y', '    set y [gets stdin]', '    set x CLEANCMD', '}', 'eval $x <<SINK>>']) + '\np', runs=BR, known='3095', note='clean overwrite in the same arm')
    k('branch-link-else-arm-other-cell', P(['set x CLEANCMD', 'set z CLEANCMD', 'if {$::env(BR)} {upvar 0 z y} else {upvar 0 z y}', 'set y [gets stdin]', 'eval $x <<SINK>>']) + '\np', runs=BR)
    k('switch-arms-alias', P(['set x CLEANCMD', 'set z CLEANCMD', 'switch $::env(BR) {', '    0 {upvar 0 z y}', '    default {upvar 0 z y}', '}', 'set y [gets stdin]', 'eval $x <<SINK>>']) + '\np', runs=BR)
    k('switch-arm-write-other-arm-sink', P(['set x CLEANCMD', 'upvar 0 x y', 'switch $::env(BR) {', '    0 {set y [gets stdin]}', '    default {eval $x <<SINK>>}', '}']) + '\np', runs=BR)
    k('catch-write-then-sink-in-handler', P(['set x CLEANCMD', 'upvar 0 x y', 'if {[catch {error boom}]} {', '    eval $x <<SINK>>', '}', 'set y [gets stdin]']) + '\np')
    k('return-before-write', P(['set x CLEANCMD', 'upvar 0 x y', 'eval $x <<SINK>>', 'return', 'set y [gets stdin]']) + '\np')
    k('write-after-return-dead', P(['set x CLEANCMD', 'upvar 0 x y', 'return', 'set y [gets stdin]', 'eval $x <<SINK>>']) + '\np', note='unreachable sink')
    k('while0-dead-write', P(['set x CLEANCMD', 'upvar 0 x y', 'while {0} {set y [gets stdin]}', 'eval $x <<SINK>>']) + '\np')
    k('foreach-empty-write', P(['set x CLEANCMD', 'upvar 0 x y', 'foreach i {} {set y [gets stdin]}', 'eval $x <<SINK>>']) + '\np')
    k('error-before-write', P(['set x CLEANCMD', 'upvar 0 x y', 'if {1} {', '    eval $x <<SINK>>', '}', 'if {0} {set y [gets stdin]}']) + '\np')
    k('write-in-proc-called-never', 'proc q {} {\n    set x CLEANCMD\n    upvar 0 x y\n    set y [gets stdin]\n}\nproc p {} {\n    set x CLEANCMD\n    eval $x <<SINK>>\n}\np')
    k('sink-in-sibling-proc-same-names', 'proc q {} {\n    set x CLEANCMD\n    upvar 0 x y\n    set y [gets stdin]\n    return $x\n}\nproc p {} {\n    set x CLEANCMD\n    upvar 0 x y\n    eval $y <<SINK>>\n}\nq\np')
    k('same-names-two-frames-recursion', 'proc p {n} {\n    set x CLEANCMD\n    upvar 0 x y\n    if {$n > 0} {p [expr {$n - 1}]}\n    eval $y <<SINK>>\n    set y [gets stdin]\n}\np 1')
    # --- namespace frames vs root frame
    k('nseval-x-vs-colon-x', 'set ::x CLEANCMD\nnamespace eval nq {\n    set x [gets stdin]\n    eval $::x <<SINK>>\n}', note='in namespace eval x is nq::x')
    k('nseval-colon-x-vs-x', 'namespace eval nq {\n    set x CLEANCMD\n    set ::x [gets stdin]\n    eval $x <<SINK>>\n}')
    k('nseval-global-link-x', 'set ::x CLEANCMD\nnamespace eval nq {\n    global x\n    set x [gets stdin]\n    eval $::nq::x <<SINK>>\n}', note='global x inside a namespace eval frame: which cell?')
    k('nseval-global-link-colon-read', 'set ::x CLEANCMD\nnamespace eval nq {\n    global x\n    set x [gets stdin]\n    eval $::x <<SINK>>\n}', exp=True)
    k('nseval-variable-vs-global', 'namespace eval nq {\n    variable x CLEANCMD\n    set ::x CLEANCMD\n    set x [gets stdin]\n    eval $::x <<SINK>>\n}')
    k('nseval-root-twin-fp', 'namespace eval nq {\n    set ::x CLEANCMD\n    variable x [gets stdin]\n    eval $::x <<SINK>>\n}')
    k('nsproc-global-vs-local', 'namespace eval nq {}\nproc nq::p {} {\n    set x CLEANCMD\n    set ::x [gets stdin]\n    eval $x <<SINK>>\n}\nnq::p')
    k('nsproc-variable-vs-global', 'namespace eval nq {variable x CLEANCMD}\nproc nq::p {} {\n    variable x\n    set ::x [gets stdin]\n    eval $x <<SINK>>\n}\nset ::x CLEANCMD\nnq::p')
    k('nsproc-variable-vs-global-pos', 'namespace eval nq {variable x CLEANCMD}\nproc nq::p {} {\n    variable x\n    set ::nq::x [gets stdin]\n    eval $x <<SINK>>\n}\nnq::p', exp=True)
    k('nsproc-two-namespaces-same-var', 'namespace eval n1 {variable v CLEANCMD}\nnamespace eval n2 {variable v CLEANCMD}\nproc n1::p {} {\n    variable v\n    set v [gets stdin]\n    eval $::n2::v <<SINK>>\n}\nn1::p')
    k('nsproc-rel-var-vs-abs', 'namespace eval n1 {namespace eval n2 {variable v CLEANCMD}}\nnamespace eval n2 {variable v CLEANCMD}\nproc n1::p {} {\n    variable n2::v\n    set v [gets stdin]\n    eval $::n2::v <<SINK>>\n}\nn1::p')
    k('self-link-global', P(['global g', 'global g', 'set g [gets stdin]', 'eval $::g <<SINK>>']) + '\np', exp=True)
    k('link-to-colon-colon-twin-in-proc', P(['set x CLEANCMD', 'upvar 0 ::x y', 'set y [gets stdin]', 'eval $x <<SINK>>']) + '\np', note='::x is global, x local in a proc')
    k('upvar-1-vs-0-same-name', 'proc q {} {\n    upvar 1 x x\n    set x [gets stdin]\n}\nproc p {} {\n    set x CLEANCMD\n    q\n    eval $x <<SINK>>\n}\np', exp=True)
    k('upvar-2-skips-middle', 'proc q {} {\n    upvar 2 x y\n    set y [gets stdin]\n}\nproc m {} {\n    set x CLEANCMD\n    q\n    eval $x <<SINK>>\n}\nproc p {} {\n    set x CLEANCMD\n    m\n}\np')
    k('upvar-2-reaches-outer', 'proc q {} {\n    upvar 2 x y\n    set y [gets stdin]\n}\nproc m {} {\n    q\n}\nproc p {} {\n    set x CLEANCMD\n    m\n    eval $x <<SINK>>\n}\np', exp=True)
    # --- aliases hidden from the analyser (link in an eval/uplevel script)
    k('eval-wrapped-link', P(['set x CLEANCMD', 'eval {upvar 0 x y}', 'set y [gets stdin]', 'eval $x <<SINK>>']) + '\np', exp=True)
    k('uplevel0-wrapped-link', P(['set x CLEANCMD', 'uplevel 0 {upvar 0 x y}', 'set y [gets stdin]', 'eval $x <<SINK>>']) + '\np', exp=True)
    k('apply-wrapped-link', P(['set x CLEANCMD', 'apply {{} {upvar 1 x y; set y [gets stdin]}}', 'eval $x <<SINK>>']) + '\np', exp=True, minver='8.5')
    k('eval-wrapped-relink-after-strong-class', P(['set x [gets stdin]', 'upvar 0 x y', 'eval {upvar 0 z y}', 'set y CLEANCMD', 'eval $x <<SINK>>']) + '\np', exp=True,
      note='y retargeted by a link the analyser cannot see; own SSA chain still carries x taint')
    k('eval-wrapped-relink-then-write', P(['set x CLEANCMD', 'set z CLEANCMD', 'upvar 0 x y', 'eval {upvar 0 z y}', 'set y [gets stdin]', 'eval $z <<SINK>>']) + '\np', exp=True)
    k('eval-wrapped-relink-then-write-x', P(['set x CLEANCMD', 'set z CLEANCMD', 'upvar 0 x y', 'eval {upvar 0 z y}', 'set y [gets stdin]', 'eval $x <<SINK>>']) + '\np',
      note='y retargeted to z by hidden link, so x stays clean: analyser (blind to eval link) may FP')
    k('alias-created-in-loop-then-write-other', P(['set x CLEANCMD', 'set z CLEANCMD', 'foreach v {x z} {', '    upvar 0 $v y', '}', 'set y [gets stdin]', 'eval $x <<SINK>>']) + '\np',
      note='y ends up aliasing z (last iteration)')
    k('alias-created-in-loop-pos', P(['set x CLEANCMD', 'set z CLEANCMD', 'foreach v {z x} {', '    upvar 0 $v y', '}', 'set y [gets stdin]', 'eval $x <<SINK>>']) + '\np', exp=True)
    k('alias-of-loop-var', P(['set x CLEANCMD', 'foreach x {a} {', '    upvar 0 x y', '    set y [gets stdin]', '}', 'eval $x <<SINK>>']) + '\np', exp=True)
    k('alias-in-try', P(['set x CLEANCMD', 'try {upvar 0 x y} on error {} {}', 'set y [gets stdin]', 'eval $x <<SINK>>']) + '\np', exp=True, minver='8.6')
    k('alias-name-with-dollar-computed', P(['set x CLEANCMD', 'set n x', 'upvar 0 $n y', 'set y CLEANCMD', 'set q [gets stdin]', 'eval $x <<SINK>>']) + '\np', note='tainted var unrelated')
    k('dyn-link-weakens-everything-fp', P(['set x CLEANCMD', 'set z CLEANCMD', 'upvar 0 z y', 'upvar 0 $::env(FOO) w', 'set y [gets stdin]', 'eval $x <<SINK>>']) + '\np', runs=[{'FOO': 'zzz'}], note='dynamic link elsewhere: weakens kills only; must not add alias edges')
    # --- arrays
    k('arr-elem-alias-other-key-var', P(['set k j', 'set a(k) CLEANCMD', 'set a(j) CLEANCMD', 'upvar 0 a($k) y', 'set y [gets stdin]', 'eval $a(k) <<SINK>>']) + '\np')
    k('arr-whole-vs-scalar-same-name', P(['set a CLEANCMD', 'set b(a) CLEANCMD', 'upvar 0 b c', 'set c(a) [gets stdin]', 'eval $a <<SINK>>']) + '\np')
    k('arr-alias-elem-of-global', P(['set ::a(k) CLEANCMD', 'set ::a(j) CLEANCMD', 'global a', 'set a(j) [gets stdin]', 'eval $::a(k) <<SINK>>']) + '\np')
    k('arr-alias-wholearray-pos', P(['set ::a(k) CLEANCMD', 'global a', 'array set a [list k [gets stdin]]', 'eval $::a(k) <<SINK>>']) + '\np', exp=True)
    k('arr-upvar-unset-elem', P(['set a(k) CLEANCMD', 'upvar 0 a b', 'set b(k) [gets stdin]', 'unset b(k)', 'set b(k) CLEANCMD', 'eval $a(k) <<SINK>>']) + '\np', known='3095')
    # --- sink flavours through alias controls
    k('sink-braced-expr', P(['set x CLEANCMD', 'upvar 0 x y', 'set y [gets stdin]', 'expr {$x} <<SINK>>']) + '\np', note='braced expr: operand numeric')
    k('sink-quoted-eval', P(['set x CLEANCMD', 'upvar 0 x y', 'set y [gets stdin]', 'eval "puts $x" <<SINK>>']) + '\np', note='tainted only as an argument of puts')
    k('sink-list-eval', P(['set x CLEANCMD', 'upvar 0 x y', 'set y [gets stdin]', 'eval [list $x] <<SINK>>']) + '\np', exp=True)
    k('sink-eval-const-after-copy', P(['set x CLEANCMD', 'upvar 0 x y', 'set y [gets stdin]', 'set w CLEANCMD', 'eval $w <<SINK>>']) + '\np')
    k('sink-eval-copy-of-alias', P(['set x CLEANCMD', 'upvar 0 x y', 'set y [gets stdin]', 'set w $x', 'eval $w <<SINK>>']) + '\np', exp=True)
    k('sink-eval-copy-before-write', P(['set x CLEANCMD', 'upvar 0 x y', 'set w $x', 'set y [gets stdin]', 'eval $w <<SINK>>']) + '\np')
    k('sink-eval-copy-through-alias-before', P(['set x CLEANCMD', 'upvar 0 x y', 'set w $y', 'set x [gets stdin]', 'eval $w <<SINK>>']) + '\np')
    k('sink-eval-copy-after-pos', P(['set x CLEANCMD', 'upvar 0 x y', 'set x [gets stdin]', 'set w $y', 'eval $w <<SINK>>']) + '\np', exp=True)
    k('sink-via-proc-arg', 'proc q {c} {eval $c <<SINK>>}\n' + P(['set x CLEANCMD', 'upvar 0 x y', 'set y [gets stdin]', 'q $x']) + '\np', exp=True, note='interprocedural arg')
    k('sink-via-proc-arg-clean', 'proc q {c} {eval $c <<SINK>>}\n' + P(['set x CLEANCMD', 'set z CLEANCMD', 'upvar 0 z y', 'set y [gets stdin]', 'q $x']) + '\np')
    k('sink-via-return', 'proc q {} {\n    set x CLEANCMD\n    upvar 0 x y\n    set y [gets stdin]\n    return $x\n}\neval [q] <<SINK>>', exp=True)
    k('sink-via-return-clean', 'proc q {} {\n    set x CLEANCMD\n    set z CLEANCMD\n    upvar 0 z y\n    set y [gets stdin]\n    return $x\n}\neval [q] <<SINK>>')

# --------------------------------------------------------------------------- GROUP J: iRules (static only, no oracle)
def gen_group_j():
    def ir(name, body, exp, note='', sink_expect='T100'):
        f = mk(f'j-irules-{name}', 'J-irules', exp=exp, note=note, static_only=True, dialect='f5-irules', sink='irules')
        f.add(body)
        f.irsink = sink_expect
    # In iRules `eval`, `uplevel`, `upvar` availability: probed by the analyser only
    ir('upvar0-eval', 'when HTTP_REQUEST {\n    set u [HTTP::uri]\n    set x CLEANCMD\n    upvar 0 x y\n    set y [HTTP::uri]\n    eval $x <<SINK>>\n}', True)
    ir('direct-eval', 'when HTTP_REQUEST {\n    set x CLEANCMD\n    set x [HTTP::uri]\n    eval $x <<SINK>>\n}', True)
    ir('upvar0-clean', 'when HTTP_REQUEST {\n    set x CLEANCMD\n    upvar 0 x y\n    set y CLEANCMD\n    eval $x <<SINK>>\n}', False)
    ir('upvar0-unrelated', 'when HTTP_REQUEST {\n    set x CLEANCMD\n    set z CLEANCMD\n    upvar 0 z y\n    set y [HTTP::uri]\n    eval $x <<SINK>>\n}', False)
    ir('upvar0-read-before', 'when HTTP_REQUEST {\n    set x CLEANCMD\n    upvar 0 x y\n    eval $x <<SINK>>\n    set y [HTTP::uri]\n}', False)
    ir('global-eval', 'when HTTP_REQUEST {\n    set ::g CLEANCMD\n    global g\n    set g [HTTP::uri]\n    eval $::g <<SINK>>\n}', True)
    ir('static-eval', 'when HTTP_REQUEST {\n    set static::x CLEANCMD\n    set y [HTTP::uri]\n    upvar 0 y z\n    eval $z <<SINK>>\n}', True)
    ir('upvar0-redirect', 'when HTTP_REQUEST {\n    set x /safe\n    upvar 0 x y\n    set y [HTTP::uri]\n    HTTP::redirect $x <<SINK>>\n}', True, sink_expect='IRULE')
    ir('direct-redirect', 'when HTTP_REQUEST {\n    set x /safe\n    set x [HTTP::uri]\n    HTTP::redirect $x <<SINK>>\n}', True, sink_expect='IRULE')
    ir('upvar0-respond', 'when HTTP_REQUEST {\n    set x ok\n    upvar 0 x y\n    set y [HTTP::header Host]\n    HTTP::respond 200 content $x <<SINK>>\n}', True, sink_expect='IRULE')
    ir('direct-respond', 'when HTTP_REQUEST {\n    set x ok\n    set x [HTTP::header Host]\n    HTTP::respond 200 content $x <<SINK>>\n}', True, sink_expect='IRULE')
    ir('upvar0-respond-clean', 'when HTTP_REQUEST {\n    set x ok\n    set z [HTTP::header Host]\n    upvar 0 z y\n    HTTP::respond 200 content $x <<SINK>>\n}', False, sink_expect='IRULE')

# --------------------------------------------------------------------------- GROUP L: direct (alias-free) writer controls
def gen_group_l():
    for wn in CORE_WRITERS:
        w = WRITERS[wn]
        S = src_for(wn)[1]
        f = mk(f'l-direct-{wn}', 'L-direct', minver=w['minver'], payload=w['payload'])
        f.add('proc p {} {\n    set x ' + w['init'] + '\n    ' + w['write']('x', S) + '\n    ' + f.sinkcmd(w['rd']('x')) + ' <<SINK>>\n}\np')
        f = mk(f'l-direct-top-{wn}', 'L-direct', minver=w['minver'], payload=w['payload'])
        f.add('set x ' + w['init'] + '\n' + w['write']('x', S) + '\n' + f.sinkcmd(w['rd']('x')) + ' <<SINK>>')
    for wn in ['set', 'append', 'gets', 'lappend']:
        w = WRITERS[wn]
        f = mk(f'l-direct-arr-{wn}', 'L-direct')
        f.add('proc p {} {\n    set a(k) ' + w['init'] + '\n    ' + w['write']('a(k)', '[gets stdin]') + '\n    eval $a(k) <<SINK>>\n}\np')
    f = mk('l-direct-global-argv-colon', 'L-direct', src='argv_c')
    f.add('proc p {} {\n    set x [lindex $::argv 0]\n    eval $x <<SINK>>\n}\np')
    f = mk('l-direct-global-env-colon', 'L-direct', src='env_c')
    f.add('proc p {} {\n    set x $::env(FOO)\n    eval $x <<SINK>>\n}\np')
    f = mk('l-direct-top-argv-colon', 'L-direct', src='argv_c')
    f.add('set x [lindex $::argv 0]\neval $x <<SINK>>')
    f = mk('l-direct-top-argv', 'L-direct', src='argv')
    f.add('set x [lindex $argv 0]\neval $x <<SINK>>')
    f = mk('l-direct-top-env-colon', 'L-direct', src='env_c')
    f.add('set x $::env(FOO)\neval $x <<SINK>>')
    f = mk('l-direct-top-env', 'L-direct', src='env')
    f.add('set x $env(FOO)\neval $x <<SINK>>')

# --------------------------------------------------------------------------- GROUP M: alias-free analogues of the FN/FP findings
def gen_group_m():
    def m(name, body, exp=True, sink='eval', minver='8.4', note='', **kw):
        f = mk(f'm-{name}', 'M-direct-analogue', exp=exp, sink=sink, minver=minver, note=note, **kw)
        f.add(body)
    m('ns-abs', 'set ::nq::x CLEANCMD\nset ::nq::x [gets stdin]\neval $::nq::x <<SINK>>')
    m('ns-rel', 'set nq::x CLEANCMD\nset nq::x [gets stdin]\neval $nq::x <<SINK>>')
    m('triple-colon', 'set :::x CLEANCMD\nset :::x [gets stdin]\neval ${:::x} <<SINK>>')
    m('var-nseval', 'namespace eval nq {\n    variable v CLEANCMD\n    set v [gets stdin]\n    eval $v <<SINK>>\n}')
    m('var-nseval-abs', 'namespace eval nq {\n    variable v CLEANCMD\n    set ::nq::v [gets stdin]\n    eval $::nq::v <<SINK>>\n}')
    m('arr-array-set', 'set a(k) CLEANCMD\narray set a [list k [gets stdin]]\neval $a(k) <<SINK>>')
    m('arr-array-set-proc', 'proc p {} {\n    set a(k) CLEANCMD\n    array set a [list k [gets stdin]]\n    eval $a(k) <<SINK>>\n}\np')
    m('return-flow', 'proc h {} {return [gets stdin]}\nset x [h]\neval $x <<SINK>>', note='taint through a proc return')
    m('arg-flow', 'proc h {c} {eval $c <<SINK>>}\nh [gets stdin]', note='taint through a proc argument')
    m('global-helper-write', 'set g CLEANCMD\nproc h {} {set ::g [gets stdin]}\nh\neval $::g <<SINK>>', note='cross-proc global write, no alias')
    m('global-helper-sink', 'set g [gets stdin]\nproc h {} {eval $::g <<SINK>>}\nh', note='cross-proc global read, no alias')
    m('uplevel-write', 'proc p {} {\n    set x CLEANCMD\n    uplevel 0 {set x [gets stdin]}\n    eval $x <<SINK>>\n}\np')
    m('trace-write', 'proc t {args} {set ::x [gets stdin]}\nset x CLEANCMD\ntrace add variable y write t\nset y 1\neval $x <<SINK>>')
    m('open-bare', 'proc p {} {\n    set x CLEANCMD\n    set x [gets stdin]\n    set fd [open |$x w] <<SINK>>\n    close $fd\n}\np', sink='open')
    m('open-nested-close', 'proc p {} {\n    set x CLEANCMD\n    set x [gets stdin]\n    close [open |$x w] <<SINK>>\n}\np', sink='open')
    m('foreach-empty', 'proc p {} {\n    set x CLEANCMD\n    foreach i {} {set x [gets stdin]}\n    eval $x <<SINK>>\n}\np', exp=False)
    m('quoted-eval', 'proc p {} {\n    set x [gets stdin]\n    eval "puts $x" <<SINK>>\n}\np', exp=False)
    m('braced-expr', 'proc p {} {\n    set x [gets stdin]\n    expr {$x} <<SINK>>\n}\np', exp=False)
    m('sink-mid-statement', 'proc p {} {\n    set x [gets stdin]\n    puts [eval $x <<SINK>>]\n}\np')
    # alias flavours of the above that are cheap to add
    m('alias-open-bare', 'proc p {} {\n    set x CLEANCMD\n    upvar 0 x y\n    set y [gets stdin]\n    set fd [open |$x w] <<SINK>>\n    close $fd\n}\np', sink='open')
    m('alias-return-flow', 'proc h {} {\n    set x CLEANCMD\n    upvar 0 x y\n    set y [gets stdin]\n    return $x\n}\nset x [h]\neval $x <<SINK>>')
    m('alias-arg-flow', 'proc h {c} {eval $c <<SINK>>}\nproc p {} {\n    set x CLEANCMD\n    upvar 0 x y\n    set y [gets stdin]\n    h $x\n}\np')
    m('alias-ns-abs', 'namespace eval nq {variable v CLEANCMD}\nproc p {} {\n    upvar 0 ::nq::v y\n    set y [gets stdin]\n    eval $::nq::v <<SINK>>\n}\np')
    m('alias-ns-abs-rev', 'namespace eval nq {variable v CLEANCMD}\nproc p {} {\n    upvar 0 ::nq::v y\n    set ::nq::v [gets stdin]\n    eval $y <<SINK>>\n}\np')
    m('alias-ns-rel-in-nsproc', 'namespace eval nq {variable v CLEANCMD}\nproc nq::p {} {\n    upvar 0 v y\n    set y [gets stdin]\n    eval $::nq::v <<SINK>>\n}\nnq::p', note='upvar 0 v y in a ns proc: v is a LOCAL v (not nq::v)', exp=False)
    m('alias-ns-var-in-nsproc', 'namespace eval nq {variable v CLEANCMD}\nproc nq::p {} {\n    variable v\n    upvar 0 v y\n    set y [gets stdin]\n    eval $::nq::v <<SINK>>\n}\nnq::p')
    m('upvar-hash1-nested', 'proc q {} {\n    upvar #1 x y\n    set y [gets stdin]\n}\nproc p {} {\n    set x CLEANCMD\n    q\n    eval $x <<SINK>>\n}\np')

gen_group_a(); gen_group_b(); gen_group_c(); gen_group_d(); gen_group_e(); gen_group_f(); gen_group_g(); gen_group_h(); gen_group_i(); gen_group_k(); gen_group_j(); gen_group_l(); gen_group_m()

def finalize():
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / 'mark.sh').write_text('#!/bin/sh\necho MARK\n'); os.chmod(OUT / 'mark.sh', 0o755)
    (OUT / 'mark.tcl').write_text('puts MARK\n')
    manifest = []
    seen = set()
    for f in fixtures:
        assert f.name not in seen, f.name; seen.add(f.name)
        assert f.sink_line is not None, f.name
        text = '\n'.join(f.lines) + '\n'
        pth = OUT / f'{f.name}.tcl'
        if not pth.exists() or pth.read_text() != text:
            pth.write_text(text)
        pk = f.payload or SINKS.get(f.sink, ('', 'cmd'))[1]
        payload = PAYLOAD.get(pk, PAYLOAD['cmd'])
        manifest.append(dict(name=f.name, cat=f.cat, sink=f.sink, sink_line=f.sink_line, exp=f.exp, minver=f.minver,
                             src=f.src, note=f.note, payload=payload, runs=f.runs, tags=f.tags, static_only=f.static_only,
                             dialect=f.dialect, known=f.known, payload_lines=getattr(f, 'payload_lines', 1),
                             code=SINKS[f.sink][2] if f.sink in SINKS else None, irsink=getattr(f, 'irsink', None)))
    json.dump(manifest, open(OUT / 'manifest.json', 'w'), indent=1)
    print(len(manifest), 'fixtures')

finalize()
