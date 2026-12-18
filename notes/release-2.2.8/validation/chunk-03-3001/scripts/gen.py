#!/usr/bin/env python3
"""Generate the #3001 differential fixtures into ../fx/*.tcl.

Every fixture starts with `puts "FXMARK <name>"` (used to split batched `tcl opt` output),
sets ::n/::ns::n, defines a caller `q`, then drives it for f=0 and f=1 and prints rc, result
and the global state.  Errors are caught, so stderr is normally empty.
"""
import itertools
from pathlib import Path

root = Path(__file__).resolve().parent.parent
fx = root / 'fx'
fx.mkdir(exist_ok=True)
for f in fx.glob('*.tcl'):
    f.unlink()

HEAD = 'set ::n 0\nnamespace eval ns {variable n 0}\n'
DRIVER = r'''
proc dump {} {
    set o {}
    foreach v {::n ::ns::n} {
        if {[info exists $v]} {lappend o "$v=[set $v]"} else {lappend o "$v=-"}
    }
    return $o
}
foreach f {0 1} {
    set rc [catch {%s $f} r]
    puts "f=$f rc=$rc r=<$r> [dump]"
}
'''

# key: (prelude, call, post)   post runs after the caller is defined, before the driver
callees = {
 'nsvar':      ('namespace eval ns {proc inc {} {variable n; incr n}}', 'ns::inc', ''),
 'glob':       ('proc ginc {} {global n; incr n}', 'ginc', ''),
 'up1':        ('proc ginc {} {upvar 1 n x; incr x}', 'ginc', ''),
 'uplincr':    ('proc ginc {} {uplevel 1 {incr n}}', 'ginc', ''),
 'uplvar':     ('proc ginc {} {uplevel 1 {variable n; incr n}}', 'ginc', ''),
 'uplglob':    ('proc ginc {} {uplevel 1 {global n; incr n}}', 'ginc', ''),
 'uplnsup':    ('proc ginc {} {uplevel 1 {namespace upvar ns n n; incr n}}', 'ginc', ''),
 'upvar0':     ('proc ginc {} {upvar #0 n x; incr x}', 'ginc', ''),
 'upvar0ns':   ('proc ginc {} {upvar #0 ns::n x; incr x}', 'ginc', ''),
 'nsupc':      ('proc ginc {} {namespace upvar ns n n; incr n}', 'ginc', ''),
 'compup':     ('proc ginc {} {set v n; upvar 1 $v x; incr x}', 'ginc', ''),
 'compglob':   ('proc ginc {} {set v n; global $v; incr n}', 'ginc', ''),
 'evalvar':    ('namespace eval ns {proc inc {} {eval {variable n; incr n}}}', 'ns::inc', ''),
 'evalup':     ('proc ginc {} {eval {upvar 1 n x; incr x}}', 'ginc', ''),
 'bump':       ('proc bump {nm} {upvar 1 $nm x; incr x}', 'bump n', ''),
 'bumpg':      ('proc bump {nm} {global $nm; incr $nm}', 'bump n', ''),
 'redef':      ('proc ginc {} {}', 'ginc', 'rename ginc {}; proc ginc {} {upvar 1 n x; incr x}'),
 'later_up':   ('', 'ginc', 'proc ginc {} {upvar 1 n x; incr x}'),
 'later_glob': ('', 'ginc', 'proc ginc {} {global n; incr n}'),
 'later_nop':  ('', 'ginc', 'proc ginc {} {}'),
 'redef_ns':   ('namespace eval ns {proc inc {} {variable n; incr n}}', 'ns::inc',
                'namespace eval ns {proc inc {} {upvar 1 n x; incr x}}'),
 'alias_nsv':  ('namespace eval ns {proc inc {} {variable n; incr n}}\ninterp alias {} ai {} ns::inc', 'ai', ''),
 'alias_up':   ('proc ginc {} {upvar 1 n x; incr x}\ninterp alias {} ai {} ginc', 'ai', ''),
 'alias_bump': ('proc bump {nm} {upvar 1 $nm x; incr x}\ninterp alias {} ai {} bump n', 'ai', ''),
 'alias_late': ('proc ginc {} {upvar 1 n x; incr x}', 'ai', 'interp alias {} ai {} ginc'),
 'ens_up':     ('namespace eval ns {proc _inc {} {upvar 1 n x; incr x}; namespace ensemble create -map {inc _inc}}', 'ns inc', ''),
 'ens_var':    ('namespace eval ns {proc _inc {} {variable n; incr n}; namespace ensemble create -map {inc _inc}}', 'ns inc', ''),
 'oo_var':     ('oo::class create C {variable n; constructor {} {set n 0}; method inc {} {incr n}}\nC create o', 'o inc', ''),
 'oo_up':      ('oo::class create C {method inc {} {upvar 1 n x; incr x}}\nC create o', 'o inc', ''),
 'oo_upl':     ('oo::class create C {method inc {} {uplevel 1 {incr n}}}\nC create o', 'o inc', ''),
 'oo_glob':    ('oo::class create C {method inc {} {global n; incr n}}\nC create o', 'o inc', ''),
 'setg':       ('proc ginc {} {set ::n 5}', 'ginc', ''),
 'setns':      ('proc ginc {} {set ::ns::n 9}', 'ginc', ''),
 'apply_ns':   ('', 'apply {{} {variable n; incr n} ns}', ''),
 'apply_glob': ('', 'apply {{} {global n; incr n}}', ''),
 'apply_up':   ('', 'apply {{} {upvar 1 n x; incr x}}', ''),
 'nop':        ('proc ginc {} {}', 'ginc', ''),
 'trans2':     ('proc inner {} {upvar 2 n x; incr x}\nproc ginc {} {inner}', 'ginc', ''),
 'trans_ns':   ('namespace eval ns {proc inc {} {variable n; incr n}}\nproc ginc {} {ns::inc}', 'ginc', ''),
 'dyn_up':     ('set ::script {upvar 1 n x; incr x}\nproc ginc {} {eval $::script}', 'ginc', ''),
 'dyn_glob':   ('set ::script {global n; incr n}\nproc ginc {} {eval $::script}', 'ginc', ''),
 'uplvl1':     ('proc ginc {} {uplevel #1 {incr n}}', 'ginc', ''),
 'nsev':       ('proc ginc {} {namespace eval ns {incr n}}', 'ginc', ''),
 'upvarq':     ('proc ginc {} {upvar 1 ::n x; incr x}', 'ginc', ''),
 'rename_up':  ('proc old {} {upvar 1 n x; incr x}\nrename old ginc', 'ginc', ''),
 'wrap_up':    ('proc ginc2 {} {upvar 1 n x; incr x}\nproc ginc {} {ginc2}', 'ginc', ''),
}

# key: (where, body, prelude_extra)  CALL is substituted
callers = {
 'plain':    ('global', 'set n 1; CALL; return $n', ''),
 'plain_ns': ('ns',     'set n 1; CALL; return $n', ''),
 'catch':    ('global', 'set n 1; catch {CALL}; return $n', ''),
 'if':       ('global', 'set n 1; if {$f} {CALL}; return $n', ''),
 'var':      ('ns',     'variable n; set n 1; CALL; return $n', ''),
 'global':   ('global', 'global n; set n 1; CALL; return $n', ''),
 'upv0':     ('global', 'upvar #0 n n; set n 1; CALL; return $n', ''),
 'upv0ns':   ('global', 'upvar #0 ns::n n; set n 1; CALL; return $n', ''),
 'nsup':     ('global', 'namespace upvar ns n n; set n 1; CALL; return $n', ''),
 'nsup_rt':  ('global', 'set l n; namespace upvar ns n $l; set n 1; CALL; return $n', ''),
 'eval_lnk': ('global', 'eval {global n}; set n 1; CALL; return $n', ''),
 'upl0_lnk': ('global', 'uplevel 0 {global n}; set n 1; CALL; return $n', ''),
 'rt_lnk':   ('global', 'eval $::lnk; set n 1; CALL; return $n', 'set ::lnk {global n}\n'),
 'rt_lnkv':  ('ns',     'eval $::lnk; set n 1; CALL; return $n', 'set ::lnk {variable n}\n'),
}

extra_callers = {
 'info':     ('global', 'set n 1; CALL; return "[info exists n]:$n"', ''),
 'trace_r':  ('global', 'set n 1; trace add variable n read {apply {{a b c} {puts R}}}; CALL; return $n', ''),
 'trace_w':  ('global', 'trace add variable n write {apply {{a b c} {puts W}}}; set n 1; CALL; return $n', ''),
 'loop':     ('global', 'set n 1; foreach i {1 2} {CALL}; return $n', ''),
 'try':      ('global', 'set n 1; try {CALL} finally {puts F}; return $n', ''),
 'cond':     ('global', 'set n 1; if {[catch {CALL}]} {puts E}; return $n', ''),
 'incr':     ('global', 'set n 1; CALL; incr n; return $n', ''),
 'expr':     ('global', 'set n 1; CALL; return [expr {$n + 1}]', ''),
 'locals':   ('global', 'set n 1; CALL; return [info locals]', ''),
 'subst':    ('global', 'set n 1; set r [CALL]; return $n', ''),
 'param':    ('global', 'CALL; return $n', 'PARAM'),
 'while':    ('global', 'set n 1; set i 0; while {$i < 2} {incr i; CALL}; return $n', ''),
 'twice':    ('global', 'set n 1; CALL; CALL; return $n', ''),
 'sink':     ('global', 'set n 1; set m [expr {$n + 5}]; CALL; return "$m $n"', ''),
 'dead':     ('global', 'set n 1; CALL; set n 2; return $n', ''),
 'deadpre':  ('global', 'set n 1; set n 2; CALL; return $n', ''),
}
extra_callees = ['nsvar', 'glob', 'up1', 'uplincr', 'uplvar', 'nsupc', 'compup', 'bump', 'later_up']


def emit(name, pre, caller_where, body, call, post, cextra='', param=False, drv='q'):
    lines = ['puts "FXMARK %s"' % name, HEAD.rstrip()]
    if pre:
        lines.append(pre)
    if cextra and cextra != 'PARAM':
        lines.append(cextra.rstrip())
    b = body.replace('CALL', call)
    sig = '{f}'
    if cextra == 'PARAM':
        sig = '{f {n 1}}'
    if caller_where == 'global':
        lines.append('proc q %s {%s}' % (sig, b))
        d = 'q'
    else:
        lines.append('namespace eval ns {proc q %s {%s}}' % (sig, b))
        d = 'ns::q'
    if post:
        lines.append(post)
    lines.append(DRIVER % d)
    (fx / (name + '.tcl')).write_text('\n'.join(lines) + '\n')


count = 0
for (ck, (pre, call, post)), (kk, (where, body, ce)) in itertools.product(callees.items(), callers.items()):
    emit('c_%s__%s' % (ck, kk), pre, where, body, call, post, ce); count += 1
for ck in extra_callees:
    pre, call, post = callees[ck]
    for kk, (where, body, ce) in extra_callers.items():
        emit('e_%s__%s' % (ck, kk), pre, where, body, call, post, ce); count += 1
print('generated', count, 'caller/callee fixtures')

# ---- caller shapes that are not a plain proc -------------------------------------------------
shapes = {}
for ck in ['nsvar', 'glob', 'up1', 'uplincr', 'nsupc', 'bump', 'nop']:
    pre, call, post = callees[ck]
    shapes['lambda_' + ck] = (pre, post, 'proc q {f} {apply {{f} {set n 1; %s; return $n}} $f}' % call)
    shapes['method_' + ck] = (pre, post, 'oo::class create K {method q {f} {set n 1; %s; return $n}}\nK create k\nproc q {f} {k q $f}' % call)
    shapes['top_' + ck] = (pre, post, 'proc q {f} {}\nset n 1; %s; puts "top n=$n"' % call)
    shapes['nstop_' + ck] = (pre, post, 'proc q {f} {}\nnamespace eval ns {set n 1; %s; puts "nstop n=$n"}' % call)
    shapes['nsevalproc_' + ck] = (pre, post, 'namespace eval ns {variable n; proc q {f} {variable n; set n 1; %s; return $n}}\nproc qq {f} {ns::q $f}\nproc q {f} {qq $f}' % call)
    shapes['proc_in_proc_' + ck] = (pre, post, 'proc q {f} {proc inner {} {set n 1; %s; return $n}; inner}' % call)
for k, (pre, post, body) in shapes.items():
    lines = ['puts "FXMARK s_%s"' % k, HEAD.rstrip()]
    if pre: lines.append(pre)
    lines.append(body)
    if post: lines.append(post)
    lines.append(DRIVER % 'q')
    (fx / ('s_' + k + '.tcl')).write_text('\n'.join(lines) + '\n')
print('shapes', len(shapes))

# ---- hand written: stores, sinking, frame-sensitive bodies ----------------------------------
hand = {}
def H(name, text):
    hand[name] = text

H('arr_var',   'namespace eval ns {variable n; array set n {a 0}; proc inc {} {variable n; incr n(a)}}\nproc q {f} {array set n {a 1}; ns::inc; return $n(a)}')
H('arr_up',    'proc ginc {} {upvar 1 n x; incr x(a)}\nproc q {f} {array set n {a 1}; ginc; return $n(a)}')
H('arr_elem',  'namespace eval ns {variable n; proc w {} {variable n; set n(a) 7}}\nproc q {f} {set n(a) 1; ns::w; return $n(a)}')
H('arr_nsup',  'namespace eval ns {variable n; array set n {a 0}; proc w {} {variable n; set n(a) 7}}\nproc q {f} {namespace upvar ns n n; set n(a) 1; ns::w; return $n(a)}')
H('two_vars',  'namespace eval ns {variable n 0; variable m 0; proc inc {} {variable n m; incr n; incr m}}\nproc q {f} {set n 1; set m 2; ns::inc; return "$n $m"}')
H('two_vars_partial', 'namespace eval ns {variable n 0; variable m 0; proc inc {} {variable n m; incr n; incr m}}\nproc q {f} {global m; set n 1; set m 2; ns::inc; return "$n $m"}')
H('var_after', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set n 1; ns::inc; set r $n; if {$f} {global n}; return $r}')
H('var_in_cond', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set n 1; if {$f} {upvar #0 ns::n n}; ns::inc; return $n}')
H('var_in_cond2', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {if {$f} {upvar #0 ns::n n}; set n 1; ns::inc; return $n}')
H('var_in_loop',  'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {foreach i {1} {global n}; set n 1; ns::inc; return $n}')
H('var_in_catch', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {catch {global n}; set n 1; ns::inc; return $n}')
H('var_in_switch','namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {switch $f {1 {global n} default {}}; set n 1; ns::inc; return $n}')
H('var_in_try',   'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {try {global n} on error {} {}; set n 1; ns::inc; return $n}')
H('var_in_apply', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {apply {{} {uplevel 1 {global n}}}; set n 1; ns::inc; return $n}')
H('var_in_uplevel_str', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {uplevel 1 [list global n]; set n 1; ns::inc; return $n}')
H('var_by_callee', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc linkit {} {uplevel 1 {global n}}\nproc q {f} {linkit; set n 1; ns::inc; return $n}')
H('var_by_callee_up', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc linkit {} {uplevel 1 {upvar #0 ns::n n}}\nproc q {f} {linkit; set n 1; ns::inc; return $n}')
H('var_by_callee_nsup', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc linkit {} {uplevel 1 {namespace upvar ns n n}}\nproc q {f} {linkit; set n 1; ns::inc; return $n}')
H('var_by_callee_var', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nnamespace eval ns {proc q {f} {linkit2; set n 1; inc; return $n}}\nproc linkit2 {} {uplevel 1 {variable n}}')
H('var_by_arg_name', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc linkit {nm} {uplevel 1 [list global $nm]}\nproc q {f} {linkit n; set n 1; ns::inc; return $n}')
H('var_by_upvar_alias', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {upvar #0 ns::n m; set n 1; ns::inc; return "$n $m"}')
H('var_by_upvar_alias2', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {upvar #0 ns::n m; upvar 0 m n; set n 1; ns::inc; return $n}')
H('var_by_upvar0', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {upvar #0 ns::n m; upvar 0 m n; set n 1; ns::inc; return $n}')
H('var_by_upvar_chain', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {upvar #0 ns::n x; upvar 0 x y; upvar 0 y n; set n 1; ns::inc; return $n}')
H('var_by_upvar_inner', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {upvar #0 ns::n x; set n 1; ns::inc; return $x}')
H('local_unrelated_x', 'namespace eval ns {variable x 0; proc inc {} {variable x; incr x}}\nproc q {f} {set x 1; ns::inc; return $x}')
H('local_global_x_linked', 'namespace eval ns {variable x 0; proc inc {} {variable x; incr x}}\nproc q {f} {set x 1; global x; ns::inc; return $x}')
H('local_global_x_linked2', 'namespace eval ns {variable x 0; proc inc {} {variable x; incr x}}\nproc q {f} {global x; set x 1; ns::inc; return $x}')
H('qual_write', 'namespace eval ns {variable n 0; proc inc {} {set ::ns::n [expr {$::ns::n + 1}]}}\nproc q {f} {set n 1; ns::inc; return $n}')
H('qual_write_global', 'proc inc {} {incr ::n}\nproc q {f} {set n 1; inc; return $n}')
H('qual_caller_write', 'proc inc {} {incr ::n}\nproc q {f} {set ::n 1; inc; return $::n}')
H('qual_caller_write2', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set ::ns::n 1; ns::inc; return $::ns::n}')
H('qual_caller_write3', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set ns::n 1; ns::inc; return $ns::n}')
H('top_var_write', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {}\nset n 1; ns::inc; puts "top $n [set ns::n]"')
H('top_global_write', 'proc ginc {} {global n; incr n}\nproc q {f} {}\nset n 1; ginc; puts "top $n"')
H('top_in_nseval', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {}\nnamespace eval ns {set n 1; inc; puts "nseval $n"}')
H('ns_caller_var_link', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}; proc q {f} {variable n; set n 1; inc; return $n}}')
H('ns_caller_no_link', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}; proc q {f} {set n 1; inc; return $n}}')
H('ns_caller_var_later', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}; proc q {f} {set n 1; inc; variable m; return $n}}')
H('ns_caller_var_otherlocal', 'namespace eval ns {variable n 0; variable m 0; proc inc {} {variable n; incr n}; proc q {f} {variable m; set n 1; inc; return $n}}')
H('ns_caller_var_init', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}; proc q {f} {variable n 5; set n 1; inc; return $n}}')
H('ns_caller_var_multi', 'namespace eval ns {variable n 0; variable m 0; proc inc {} {variable n; incr n}; proc q {f} {variable m n; set n 1; inc; return $n}}')
H('ns_caller_var_braced', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}; proc q {f} {variable {n}; set n 1; inc; return $n}}')
H('ns_caller_var_arr', 'namespace eval ns {variable n; array set n {}; proc inc {} {variable n; set n(a) 1}; proc q {f} {variable n; set n(a) 0; inc; return $n(a)}}')
H('ns_caller_nsqual_var', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nnamespace eval ns2 {proc q {f} {variable ::ns::n; set n 1; ns::inc; return $n}}\nproc qq {f} {ns2::q $f}\nproc q {f} {qq $f}')
H('ns_caller_var_qual', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {variable ::ns::n; set n 1; ns::inc; return $n}')
H('caller_global_qual', 'proc ginc {} {global n; incr n}\nproc q {f} {global ::n; set n 1; ginc; return $n}')
H('caller_upvar_other', 'proc ginc {} {global n; incr n}\nproc q {f} {upvar #0 n m; set n 1; ginc; return "$n $m"}')
H('caller_upvar_level', 'proc ginc {} {global n; incr n}\nproc q {f} {set n 1; ginc; return $n}\nproc qq {f} {upvar 1 n n; q $f}\nproc q0 {f} {qq $f}')
H('caller_upvar_param', 'proc ginc {} {global n; incr n}\nproc q {f} {upvar #0 $f n; set n 1; ginc; return $n}')
H('caller_global_param', 'proc ginc {} {global n; incr n}\nproc q {f} {set v n; global $v; set n 1; ginc; return $n}')
H('caller_global_param2', 'proc ginc {} {global n; incr n}\nproc q {f} {if {$f} {set v n} else {set v zz}; global $v; set n 1; ginc; return $n}')
H('caller_upvar_computed_ns', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {if {$f} {set v n} else {set v zz}; namespace upvar ns n $v; set n 1; ns::inc; return $n}')
H('caller_upvar_computed_ns2', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set v [expr {$f ? "n" : "zz"}]; namespace upvar ns n $v; set n 1; ns::inc; return $n}')
H('caller_upvar_computed_ns3', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set v [string tolower N]; namespace upvar ns n $v; set n 1; ns::inc; return $n}')
H('caller_upvar_computed_ns4', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {foreach v {n} {namespace upvar ns n $v}; set n 1; ns::inc; return $n}')
H('caller_upvar_computed_up', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set v n; upvar #0 ns::n $v; set n 1; ns::inc; return $n}')
H('caller_upvar_computed_up2', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {foreach v {n} {upvar #0 ns::n $v}; set n 1; ns::inc; return $n}')
H('caller_upvar_computed_glob', 'namespace eval ns {variable n 0}\nproc ginc {} {global n; incr n}\nproc q {f} {foreach v {n} {global $v}; set n 1; ginc; return $n}')
H('caller_upvar_computed_var', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}; proc q {f} {foreach v {n} {variable $v}; set n 1; inc; return $n}}')
H('caller_variable_computed', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}; proc q {f} {set v n; variable $v; set n 1; inc; return $n}}')
H('caller_nsupvar_absolute', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {namespace upvar ::ns n n; set n 1; ns::inc; return $n}')
H('caller_nsupvar_other_name', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {namespace upvar ns n m; set n 1; ns::inc; return "$n $m"}')
H('caller_nsupvar_multi', 'namespace eval ns {variable n 0; variable z 0; proc inc {} {variable n; incr n}}\nproc q {f} {namespace upvar ns z z n n; set n 1; ns::inc; return $n}')
H('caller_nsupvar_multi2', 'namespace eval ns {variable n 0; variable z 0; proc inc {} {variable n; incr n}}\nproc q {f} {namespace upvar ns z m n n; set n 1; ns::inc; return $n}')
H('caller_nsupvar_nested', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {if {1} {namespace upvar ns n n}; set n 1; ns::inc; return $n}')
H('caller_nsupvar_inner_script', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {eval [list namespace upvar ns n n]; set n 1; ns::inc; return $n}')
H('caller_nsupvar_inner_script2', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set s "namespace upvar ns n n"; eval $s; set n 1; ns::inc; return $n}')
H('caller_nsupvar_inner_script3', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {uplevel 0 {namespace upvar ns n n}; set n 1; ns::inc; return $n}')
H('caller_nsupvar_inner_script4', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {uplevel #1 {set z 0}; namespace eval ns {}; namespace upvar ns n n; set n 1; ns::inc; return $n}')
H('caller_interp_eval', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set n 1; interp eval {} {incr ::ns::n}; ns::inc; return $n}')
H('caller_sub_proc_link', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set n 1; ns::inc; apply {{} {uplevel 1 {global n}}}; return $n}')
H('caller_callee_link_then_call', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc linkg {} {uplevel 1 {global n}}\nproc q {f} {linkg; set n 1; ns::inc; return $n}')
H('caller_callee_link_ns_inc', 'proc ginc {} {global n; incr n}\nproc linkg {} {uplevel 1 {global n}}\nproc q {f} {linkg; set n 1; ginc; return $n}')
H('caller_callee_link_ns_inc2', 'proc ginc {} {global n; incr n}\nproc linkg {} {upvar 1 n n}\nproc q {f} {set n 1; linkg; ginc; return $n}')
H('caller_callee_link_ns_inc3', 'proc ginc {} {global n; incr n}\nproc linkg {} {uplevel 1 {upvar #0 n n}}\nproc q {f} {linkg; set n 1; ginc; return $n}')
H('caller_callee_link_ns_inc4', 'proc ginc {} {global n; incr n}\nproc linkg {} {uplevel 1 {upvar #0 n n}}\nproc q {f} {set n 1; if {$f} {linkg}; ginc; return $n}')
H('caller_callee_link_ns_inc5', 'proc ginc {} {global n; incr n}\nproc linkg {} {uplevel 1 {upvar #0 n n}}\nproc q {f} {if {$f} {linkg}; set n 1; ginc; return $n}')
H('caller_callee_link_ns_inc6', 'proc ginc {} {global n; incr n}\nproc linkg {} {uplevel 1 {upvar #0 n n}}\nproc q {f} {foreach i {1} {linkg}; set n 1; ginc; return $n}')
H('caller_callee_link_ns_inc7', 'proc ginc {} {global n; incr n}\nproc linkg {} {uplevel 1 {upvar #0 n n}}\nproc q {f} {catch {linkg}; set n 1; ginc; return $n}')
H('caller_callee_link_nested', 'proc ginc {} {global n; incr n}\nproc linkg {} {uplevel 1 {upvar #0 n n}}\nproc linkg2 {} {linkg}\nproc q {f} {linkg2; set n 1; ginc; return $n}')
H('caller_callee_link_nested2', 'proc ginc {} {global n; incr n}\nproc linkg {} {uplevel 2 {upvar #0 n n}}\nproc linkg2 {} {linkg}\nproc q {f} {linkg2; set n 1; ginc; return $n}')
H('caller_callee_link_alias', 'proc ginc {} {global n; incr n}\nproc linkg {} {uplevel 1 {upvar #0 n n}}\ninterp alias {} la {} linkg\nproc q {f} {la; set n 1; ginc; return $n}')
H('caller_callee_link_late', 'proc ginc {} {global n; incr n}\nproc q {f} {linkg; set n 1; ginc; return $n}\nproc linkg {} {uplevel 1 {upvar #0 n n}}')
H('caller_callee_link_rename', 'proc ginc {} {global n; incr n}\nproc linkg0 {} {uplevel 1 {upvar #0 n n}}\nrename linkg0 linkg\nproc q {f} {linkg; set n 1; ginc; return $n}')
H('caller_callee_link_unknown', 'proc ginc {} {global n; incr n}\nproc q {f} {unknowncmd; set n 1; ginc; return $n}\nproc unknown {args} {uplevel 1 {global n}}')
H('caller_callee_link_unknown2', 'proc ginc {} {global n; incr n}\nproc q {f} {set n 1; unknowncmd; ginc; return $n}\nproc unknown {args} {uplevel 1 {global n}}')
H('caller_callee_link_trace', 'proc ginc {} {global n; incr n}\nproc q {f} {set n 1; ginc; return $n}\ntrace add execution ginc enter {apply {args {puts T}}}')
H('caller_callee_link_ensemble', 'namespace eval ens {proc l {} {uplevel 1 {global n}}; namespace ensemble create}\nproc ginc {} {global n; incr n}\nproc q {f} {ens l; set n 1; ginc; return $n}')
H('caller_callee_link_oo', 'oo::class create C {method l {} {uplevel 1 {global n}}}\nC create o\nproc ginc {} {global n; incr n}\nproc q {f} {o l; set n 1; ginc; return $n}')
H('caller_callee_link_oo2', 'oo::class create C {method l {} {uplevel 1 {global n}}}\nC create o\nproc ginc {} {global n; incr n}\nproc q {f} {set n 1; o l; ginc; return $n}')
H('caller_callee_link_upvar_name', 'proc ginc {} {global n; incr n}\nproc linkg {nm} {upvar 1 $nm x}\nproc q {f} {set n 1; linkg n; ginc; return $n}')
H('caller_callee_link_uplevel_arg', 'proc ginc {} {global n; incr n}\nproc runit {s} {uplevel 1 $s}\nproc q {f} {runit {global n}; set n 1; ginc; return $n}')
H('caller_callee_link_uplevel_arg2', 'proc ginc {} {global n; incr n}\nproc runit {s} {uplevel 1 $s}\nproc q {f} {set n 1; runit {global n}; ginc; return $n}')
H('caller_callee_link_uplevel_arg3', 'proc ginc {} {global n; incr n}\nproc runit {s} {uplevel 1 $s}\nproc q {f} {runit [list upvar #0 n n]; set n 1; ginc; return $n}')
H('caller_callee_link_uplevel_arg4', 'proc ginc {} {global n; incr n}\nproc runit {args} {uplevel 1 $args}\nproc q {f} {runit global n; set n 1; ginc; return $n}')
H('caller_callee_link_uplevel_arg5', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc runit {args} {uplevel 1 $args}\nproc q {f} {runit namespace upvar ns n n; set n 1; ns::inc; return $n}')
H('caller_callee_link_uplevel_arg6', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc runit {args} {uplevel 1 $args}\nproc q {f} {set n 1; runit namespace upvar ns n n; ns::inc; return $n}')


# --- caller frames that are not the proc's own: uplevel/namespace eval/apply inside a proc, TclOO implicit variables ---
H('x_uplevel0_body', 'proc ginc {} {global n; incr n}\nproc q {f} {uplevel #0 {set n 1; ginc; puts "n=$n"}}')
H('x_uplevel0_body2', 'proc ginc {} {global n; incr n}\nproc q {f} {uplevel #0 {set n 1; ginc; set r $n}; return $r}')
H('x_uplevel0_nsvar', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {uplevel #0 {set n 1; ns::inc; puts "n=$n"}}')
H('x_uplevel1_body', 'proc ginc {} {global n; incr n}\nproc q {f} {uplevel 1 {set n 1; ginc; puts "n=$n"}}')
H('x_uplevel1_body_ns', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {uplevel 1 {set n 1; ns::inc; puts "n=$n"}}')
H('x_nseval_in_proc', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {namespace eval ns {set n 1; inc; puts "n=$n"}}')
H('x_nseval_in_proc2', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {namespace eval ns {set n 1; inc; set r $n}; return $r}')
H('x_nseval_in_proc3', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {namespace eval ns {set n 1; inc}; return [set ns::n]}')
H('x_nseval_in_proc4', 'proc ginc {} {global n; incr n}\nproc q {f} {namespace eval :: {set n 1; ginc; puts "n=$n"}}')
H('x_apply_ns', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {apply {{} {set n 1; ns::inc; puts "n=$n"} ns}}')
H('x_apply_ns2', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {apply {{} {set n 1; inc; return $n} ns}}')
H('x_apply_ns3', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {apply {{} {variable n; set n 1; inc; return $n} ns}}')
H('x_apply_lambda_local', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {apply {{} {set n 1; ns::inc; return $n}}}')
H('x_inscope', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {namespace inscope ns {set n 1; inc; return $n}}')
H('x_interp_eval', 'proc ginc {} {global n; incr n}\nproc q {f} {interp eval {} {set n 1; ginc; puts "n=$n"}}')
H('x_oo_cv_my', 'oo::class create K {variable n; method inc {} {incr n}; method q {f} {set n 1; my inc; return $n}}\nK create k\nproc q {f} {k q $f}')
H('x_oo_cv_self', 'oo::class create K {variable n; method inc {} {incr n}; method q {f} {set n 1; [self] inc; return $n}}\nK create k\nproc q {f} {k q $f}')
H('x_oo_cv_other', 'oo::class create K {variable n; method inc {} {incr n}; method q {f} {set n 1; k inc; return $n}}\nK create k\nproc q {f} {k q $f}')
H('x_oo_cv_varinbody', 'oo::class create K {variable n; method inc {} {incr n}; method q {f} {variable n; set n 1; my inc; return $n}}\nK create k\nproc q {f} {k q $f}')
H('x_oo_cv_nolocal', 'oo::class create K {variable n; method inc {} {variable n; incr n}; method q {f} {set n 1; my inc; return $n}}\nK create k\nproc q {f} {k q $f}')
H('x_oo_cv_ctor', 'oo::class create K {variable n; constructor {} {set n 0}; method inc {} {variable n; incr n}; method q {f} {set n 1; my inc; return $n}}\nK create k\nproc q {f} {k q $f}')
H('x_oo_cv_gproc', 'oo::class create K {variable n; method q {f} {set n 1; ginc; return $n}}\nproc ginc {} {global n; incr n}\nK create k\nproc q {f} {k q $f}')
H('x_oo_cv_nsproc', 'oo::class create K {variable n; method q {f} {set n 1; ns::inc; return $n}}\nnamespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nK create k\nproc q {f} {k q $f}')
H('x_oo_cv_upvar', 'oo::class create K {variable n; method q {f} {set n 1; ginc; return $n}}\nproc ginc {} {upvar 1 n x; incr x}\nK create k\nproc q {f} {k q $f}')
H('x_oo_cv_forward', 'oo::class create K {variable n; method inc {} {incr n}; method q {f} {set n 1; my inc; return $n}}\nK create k\noo::objdefine k forward inc2 k inc\nproc q {f} {k q $f}')
H('x_oo_define_var', 'oo::class create K {method inc {} {incr n}; method q {f} {set n 1; my inc; return $n}}\noo::define K variable n\nK create k\nproc q {f} {k q $f}')
H('x_oo_objdefine_var', 'oo::class create K {method inc {} {incr n}; method q {f} {set n 1; my inc; return $n}}\nK create k\noo::objdefine k variable n\nproc q {f} {k q $f}')
H('x_oo_cv_ns', 'oo::class create K {variable n; method q {f} {set n 1; ns::inc; return $n}}\nnamespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nK create k\nproc q {f} {k q $f}')
H('x_oo_cv_ns_var', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\noo::class create K {method q {f} {variable n; set n 1; ns::inc; return $n}}\nK create k\nproc q {f} {k q $f}')
H('x_oo_cv_upns', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\noo::class create K {method q {f} {namespace upvar ::ns n n; set n 1; ns::inc; return $n}}\nK create k\nproc q {f} {k q $f}')

# stores / sinking / frame-sensitive bodies
KEEP = {'level','level0','frame','locals','vars','nscur','uplevel','upvar','level_expr_join','level_expr_join2','level_exprq','exists','level_catch','level_eval','nsparent','level_str','level_expr','uplevelvars'}
for tag, expr_ in [('level', '[info level]'), ('level0', '[info level 0]'), ('levelm1', '[expr {[info level] > 1 ? [info level -1] : "-"}]'),
                   ('frame', '[expr {[info frame] > 0}]'), ('frame1', '[dict get [info frame 0] type]'),
                   ('locals', '[lsort [info locals]]'), ('vars', '[lsort [info vars]]'), ('nscur', '[namespace current]'),
                   ('nsparent', '[namespace parent]'), ('exists', '[info exists zz]'), ('nswhich', '[namespace which -command lvl]'),
                   ('uplevel', '[uplevel 1 {info level}]'), ('uplevel0', '[uplevel 0 {info level}]'), ('uplevelvars', '[uplevel 1 {lsort [info vars]}]'),
                   ('uplevelloc', '[uplevel 1 {lsort [info locals]}]'), ('upvar', '[upvar 1 zz y; info exists y]'),
                   ('level_expr', '[expr {[info level]}]'), ('level_expr2', '[expr {[info level] + 1}]'),
                   ('level_expr_join', '[expr {[info} {level]}]'), ('level_expr_join2', '[expr 0 + {[info level]}]'),
                   ('level_str', '"L=[info level]"'), ('level_if', '[if {1} {info level}]'),
                   ('level_catch', '[catch {info level} r; set r]'), ('level_list', '[list [info level] [info level]]'),
                   ('level_string', '[string cat [info level]]'), ('level_set', '[set x [info level]]'),
                   ('level_apply', '[apply {{} {info level}}]'), ('level_eval', '[eval {info level}]'),
                   ('level_eval2', '[eval info level]'), ('level_subst', '[subst {[info level]}]'),
                   ('level_foreach', '[foreach i 1 {set r [info level]}; set r]'),
                   ('level_namespace_eval', '[namespace eval ns {info level}]'),
                   ('level_exprq', '[expr "[info level]"]'), ('level_exprq2', '[expr {"[info level]"}]'),
                   ('level_cmpl', '[expr {[info level] == 1 ? "one" : "other"}]'),
                   ('level_in_str_expr', '[expr {[string length [info level]]}]'),
                   ('script', '[file tail [info script]]'), ('args', '[info args lvl]'), ('body', '[info body lvl]'),
                   ('cmdcount', '[expr {[info cmdcount] > 0}]'), ('procs', '[info procs lvl]'), ('cmds', '[info commands lvl]')]:
    if tag not in KEEP: continue
    # procedure called from top level, from another proc, and from a namespace eval; one or two calls
    H('fs_%s_top' % tag, 'proc lvl {} {return %s}\nputs "<[lvl]>"' % expr_)
    H('fs_%s_nested' % tag, 'proc lvl {} {return %s}\nproc mid {} {lvl}\nputs "<[lvl]> <[mid]>"' % expr_)
    H('fs_%s_nsev' % tag, 'proc lvl {} {return %s}\nnamespace eval ns {puts "<[lvl]>"}\nputs "<[lvl]>"' % expr_)
    H('fs_%s_twice' % tag, 'proc lvl {} {set r %s; return $r}\nproc w {} {set a [lvl]; set b [lvl]; return "$a $b"}\nputs "<[w]> <[lvl]>"' % expr_)
    H('fs_%s_catch' % tag, 'proc lvl {} {return %s}\nproc w {} {catch {lvl} r; return $r}\nputs "<[w]> <[lvl]>"' % expr_)
    H('fs_%s_ret_var' % tag, 'proc lvl {} {set r %s; return $r}\nproc w {} {set z [lvl]; return $z}\nputs "<[w]> <[lvl]>"' % expr_)

# store elimination / sinking
H('st_dead1', 'proc q {f} {set n 1; set n 2; return $n}')
H('st_dead_call', 'proc ginc {} {upvar 1 n x; set x}\nproc q {f} {set n 1; set r [ginc]; set n 2; return "$r $n"}')
H('st_dead_call2', 'proc ginc {} {uplevel 1 {set n}}\nproc q {f} {set n 1; set r [ginc]; set n 2; return "$r $n"}')
H('st_dead_call3', 'namespace eval ns {variable n 7; proc rd {} {variable n; set n}}\nproc q {f} {set n 1; set r [ns::rd]; set n 2; return "$r $n"}')
H('st_dead_call4', 'proc ginc {} {global n; set n}\nproc q {f} {global n; set n 1; set r [ginc]; set n 2; return "$r $n"}')
H('st_dead_call5', 'proc ginc {} {global n; set n}\nproc q {f} {set n 1; set r [ginc]; set n 2; return "$r $n"}')
H('st_dead_call6', 'proc ginc {} {upvar #0 n x; set x}\nproc q {f} {set n 1; set r [ginc]; set n 2; return "$r $n"}')
H('st_dead_call7', 'proc ginc {} {namespace upvar ns n n; set n}\nproc q {f} {set n 1; set r [ginc]; set n 2; return "$r $n"}')
H('st_dead_call8', 'proc ginc {} {uplevel 1 {namespace upvar ns n n; set n}}\nproc q {f} {set n 1; set r [ginc]; set n 2; return "$r $n"}')
H('st_dead_read_callee', 'proc rd {} {uplevel 1 {set n}}\nproc q {f} {set n 1; rd; set n 2; rd}')
H('st_dead_read_callee2', 'proc rd {} {upvar 1 n x; set x}\nproc q {f} {set n 1; puts [rd]; set n 2; puts [rd]; return $n}')
H('st_dead_read_callee3', 'proc rd {nm} {upvar 1 $nm x; set x}\nproc q {f} {set n 1; puts [rd n]; set n 2; puts [rd n]; return $n}')
H('st_dead_read_callee4', 'proc rd {nm} {upvar 1 $nm x; set x}\nproc q {f} {set n 1; puts [rd n]; unset n; return [info exists n]}')
H('st_dead_read_callee5', 'proc rd {} {uplevel 1 {info exists n}}\nproc q {f} {set n 1; unset n; return [rd]}')
H('st_dead_trace', 'proc q {f} {set n 1; trace add variable n write {apply {{a b c} {puts W}}}; set n 2; return $n}')
H('st_dead_trace2', 'proc q {f} {trace add variable n read {apply {{a b c} {puts R}}}; set n 1; set m $n; return $m}')
H('st_dead_trace3', 'proc q {f} {set n 1; trace add variable n unset {apply {{a b c} {puts U}}}; unset n; return done}')
H('st_sink1', 'proc q {f} {set n [expr {1+2}]; if {$f} {return $n}; return 0}')
H('st_sink2', 'proc ginc {} {upvar 1 n x; incr x}\nproc q {f} {set n 1; if {$f} {ginc}; return $n}')
H('st_sink3', 'proc ginc {} {upvar 1 n x; incr x}\nproc q {f} {set n 1; set m $n; ginc; return "$m $n"}')
H('st_sink4', 'proc ginc {} {upvar 1 n x; incr x}\nproc q {f} {set n [string length abc]; set m [expr {$n * 2}]; ginc; return "$m $n"}')
H('st_sink5', 'proc ginc {} {uplevel 1 {set n 99}}\nproc q {f} {set n [string length abc]; ginc; return $n}')
H('st_sink6', 'proc ginc {} {uplevel 1 {set n 99}}\nproc q {f} {set n [string length abc]; if {$f} ginc; return $n}')
H('st_sink7', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set n [string length abc]; ns::inc; return $n}')
H('st_sink8', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set n [string length abc]; if {$f} ns::inc; return "$n $ns::n"}')
H('st_sink9', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set n [string length abc]; ns::inc; return "$n [set ns::n]"}')
H('st_sink10', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set n 1; ns::inc; set n [expr {$n + 1}]; return $n}')
H('st_sink11', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set n 1; ns::inc; incr n; incr n; return $n}')
H('st_sink12', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set n 1; ns::inc; while {$n < 4} {incr n; ns::inc}; return "$n [set ns::n]"}')
H('st_sink13', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set n 1; for {set i 0} {$i < 3} {incr i} {ns::inc; incr n}; return "$n [set ns::n]"}')
H('st_sink14', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\nproc q {f} {set n 1; foreach i {a b} {ns::inc; append n $i}; return "$n [set ns::n]"}')
H('st_sink15', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n; return $n}}\nproc q {f} {set n 1; set r [ns::inc]; return "$n $r"}')
H('st_sink16', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n; return $n}}\nproc q {f} {set n 1; return "$n [ns::inc] $n"}')
H('st_sink17', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n; return $n}}\nproc q {f} {set n 1; return "[ns::inc] $n"}')
H('st_sink18', 'namespace eval ns {variable n 0; proc inc {} {variable n; incr n; return $n}}\nproc q {f} {set n 1; set n2 $n; ns::inc; return "$n2 $n"}')
H('st_sink19', 'proc ginc {} {global n; incr n; return $n}\nproc q {f} {set n 1; set r "$n [ginc] $n"; return $r}')
H('st_sink20', 'proc ginc {} {global n; incr n; return $n}\nproc q {f} {global n; set n 1; set r "$n [ginc] $n"; return $r}')
H('st_sink21', 'proc ginc {} {global n; incr n; return $n}\nproc q {f} {global n; set n 1; set r "$n [ginc] $n"; return $r}\nputs [q 1]')
H('st_lit_arr', 'namespace eval ns {variable a; array set a {x 1}; proc w {} {variable a; set a(x) 2}}\nproc q {f} {set a(x) 1; ns::w; return $a(x)}')
H('st_lit_arr2', 'namespace eval ns {variable a; array set a {x 1}; proc w {} {variable a; set a(x) 2}}\nproc q {f} {array set a {x 1}; ns::w; return $a(x)}')
H('st_lit_arr3', 'namespace eval ns {variable a; array set a {x 1}; proc w {} {variable a; array unset a}}\nproc q {f} {set a(x) 1; ns::w; return [array size a]}')

for k, text in hand.items():
    body = text
    if 'dump' not in body:
        pass
    lines = ['puts "FXMARK h_%s"' % k, HEAD.rstrip(), body]
    if 'proc q ' in body and 'FXNODRV' not in body and not k.startswith('fs_') and 'proc q {f} {}' not in body:
        top = [l for l in body.split('\n') if l.startswith('proc q0 ')]
        topq = [l for l in body.split('\n') if l.startswith('proc q ')]
        d = 'q0' if top else ('q' if topq else 'ns::q')
        lines.append(DRIVER % d)
    (fx / ('h_' + k + '.tcl')).write_text('\n'.join(lines) + '\n')
print('hand', len(hand))
print('total', len(list(fx.glob('*.tcl'))))
