#!/usr/bin/env python3
"""Second round of C141 fixtures (written after the first results): variables that a condition reads but
that the event itself binds through something other than `set` (foreach, regexp, scan, catch, lassign,
dict for, for-init, lappend, append, incr, array set, upvar...), and loop shapes whose condition block has
a phi for the variable.  Judged against `expect`:

 bind_*  : event A writes `v` and never reads it (so W211/W220 on A's write is *correct*: B's read is of B's
           own local, not A's).  The fix must not turn B's local read into an import, so A's W211 must stay.
 loop_*  : A writes mode, B's loop condition reads it first (entry edge = A's value): must be an import.
Each has a statement-read twin where it makes sense.
"""
import json, os
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'fixtures2')
os.makedirs(OUT, exist_ok=True)
for f in os.listdir(OUT):
    os.remove(os.path.join(OUT, f))
M = {}


def when(ev, body):
    body = '\n'.join('    ' + l if l else l for l in body.split('\n'))
    return 'when %s {\n%s\n}\n' % (ev, body)


def emit(fid, text, **meta):
    open(os.path.join(OUT, fid + '.irul'), 'w').write(text)
    M[fid] = meta


# binders: (name, B body defining v then reading it in a condition, twin reading by statement)
BIND = {
    'foreach':   ('foreach v {1 2} {\n    if {$v == 1} { log local0. one }\n}', 'foreach v {1 2} {\n    log local0. "v=$v"\n}'),
    'foreach_after': ('foreach x {1 2} { }\nif {$x} { log local0. one }', 'foreach x {1 2} { }\nlog local0. $x'),
    'regexp':    ('if {[regexp {^(.*)$} [HTTP::uri] -> v]} {\n    if {$v eq "x"} { log local0. one }\n}', 'if {[regexp {^(.*)$} [HTTP::uri] -> v]} {\n    log local0. "v=$v"\n}'),
    'regexp_nocond': ('regexp {^(.*)$} [HTTP::uri] -> v\nif {$v eq "x"} { log local0. one }', 'regexp {^(.*)$} [HTTP::uri] -> v\nlog local0. "v=$v"'),
    'scan':      ('scan [HTTP::uri] %d v\nif {$v} { log local0. one }', 'scan [HTTP::uri] %d v\nlog local0. "v=$v"'),
    'catch':     ('catch {expr 1} v\nif {$v} { log local0. one }', 'catch {expr 1} v\nlog local0. "v=$v"'),
    'catch_cond':('if {[catch {expr 1} v]} { log local0. "v=$v" }\nif {$v} { log local0. one }', 'if {[catch {expr 1} v]} { log local0. "v=$v" }\nlog local0. "v=$v"'),
    'lassign':   ('lassign [list 1 2] v w\nif {$v} { log local0. one }', 'lassign [list 1 2] v w\nlog local0. "v=$v"'),
    'dict_for':  ('dict for {v w} [dict create a 1] {\n    if {$v eq "a"} { log local0. one }\n}', 'dict for {v w} [dict create a 1] {\n    log local0. "v=$v"\n}'),
    'for_init':  ('for {set v 0} {$v < 3} {incr v} { log local0. one }', 'for {set v 0} {$v < 3} {incr v} { log local0. "v=$v" }'),
    'lappend':   ('lappend v 1\nif {[llength $v] > 0} { log local0. one }', 'lappend v 1\nlog local0. "v=$v"'),
    'append':    ('append v 1\nif {$v eq "1"} { log local0. one }', 'append v 1\nlog local0. "v=$v"'),
    'incr':      ('incr v\nif {$v} { log local0. one }', 'incr v\nlog local0. "v=$v"'),
    'array_set': ('array set v {a 1}\nif {$v(a)} { log local0. one }', 'array set v {a 1}\nlog local0. "$v(a)"'),
    'set_in_cond': ('if {[set v [HTTP::uri]] ne ""} { log local0. one }\nif {$v ne "x"} { log local0. two }', 'set v [HTTP::uri]\nlog local0. "v=$v"'),
    'set_in_cond2': ('if {[string length [set v [HTTP::uri]]] > 2} {\n    if {$v ne "x"} { log local0. two }\n}', 'set v [HTTP::uri]\nlog local0. "v=$v"'),
    'while_gets_style': ('set i 0\nwhile {[incr i] < 3} { set v $i }\nif {$v} { log local0. one }', 'set i 0\nwhile {[incr i] < 3} { set v $i }\nlog local0. "v=$v"'),
    'upvar_global': ('global v\nif {$v} { log local0. one }', 'global v\nlog local0. "v=$v"'),
    'set_local':  ('set v 1\nif {$v} { log local0. one }', 'set v 1\nlog local0. "v=$v"'),
    'set_in_branch_both': ('if {[HTTP::uri] eq "/"} { set v 1 } else { set v 2 }\nif {$v == 1} { log local0. one }', 'if {[HTTP::uri] eq "/"} { set v 1 } else { set v 2 }\nlog local0. "v=$v"'),
    'set_in_one_branch': ('if {[HTTP::uri] eq "/"} { set v 1 }\nif {$v == 1} { log local0. one }', 'if {[HTTP::uri] eq "/"} { set v 1 }\nlog local0. "v=$v"'),
    'set_in_switch_arm': ('switch [HTTP::uri] { / { set v 1 } default { set v 2 } }\nif {$v == 1} { log local0. one }', 'switch [HTTP::uri] { / { set v 1 } default { set v 2 } }\nlog local0. "v=$v"'),
    'set_in_while': ('set i 0\nwhile {$i < 2} { set v $i; incr i }\nif {$v} { log local0. one }', 'set i 0\nwhile {$i < 2} { set v $i; incr i }\nlog local0. "v=$v"'),
    'set_in_catch': ('catch { set v [expr {1/1}] }\nif {$v} { log local0. one }', 'catch { set v [expr {1/1}] }\nlog local0. "v=$v"'),
}
for name, (cond, tw) in BIND.items():
    for form, b in (('c', cond), ('t', tw)):
        src = when('CLIENT_ACCEPTED', 'set v 0') + when('HTTP_REQUEST', b)
        emit('c141b_bind_%s_%s' % (name, form), src, shape='bind_' + name, form='cond' if form == 'c' else 'twin', twin='c141b_bind_%s_t' % name, var='v',
             note='A writes v, never read by A-or-B-before-B-binds-it: A write should stay W211')

LOOPS = {
    'while_set': ('while {$mode < 3} { set mode [expr {$mode + 1}] }', 'set i $mode\nwhile {$i < 3} { incr i }'),
    'while_incr_body': ('while {$mode < 3} { incr mode }', 'incr mode\nwhile {$mode < 3} { incr mode }'),
    'for_step': ('for {} {$mode < 3} {incr mode} { log local0. x }', 'log local0. $mode'),
    'for_body_set': ('for {set i 0} {$i < 3} {incr i} { if {$mode == $i} { set mode 9 } }', 'for {set i 0} {$i < 3} {incr i} { log local0. $mode ; set mode 9 }'),
    'if_after_loopset': ('if {$mode} { set mode 0 }\nif {$mode == 0} { log local0. z }', 'log local0. $mode ; set mode 0\nlog local0. $mode'),
    'if_set_then_cond': ('if {$mode == 1} { set mode 2 } else { set mode 3 }\nif {$mode == 2} { log local0. z }', 'log local0. $mode\nif {[HTTP::uri] eq "/"} { set mode 2 } else { set mode 3 }\nlog local0. $mode'),
    'switch_set': ('switch -- $mode { 1 { set mode 2 } default { set mode 3 } }\nif {$mode == 2} { log local0. z }', 'log local0. $mode\nswitch -- [HTTP::uri] { 1 { set mode 2 } default { set mode 3 } }\nlog local0. $mode'),
    'cond_in_loop_body_first_read': ('foreach i {1 2} {\n    if {$mode == $i} { log local0. y }\n    set mode $i\n}', 'foreach i {1 2} {\n    log local0. $mode\n    set mode $i\n}'),
}
for name, (cond, tw) in LOOPS.items():
    for form, b in (('c', cond), ('t', tw)):
        src = when('CLIENT_ACCEPTED', 'set mode 1') + when('HTTP_REQUEST', b)
        emit('c141b_loop_%s_%s' % (name, form), src, shape='loop_' + name, form='cond' if form == 'c' else 'twin', twin='c141b_loop_%s_t' % name, var='mode',
             note='A writes mode; B reads it first, via a block whose version is a phi')

# RULE_INIT non-static variables are NOT visible to other events on BIG-IP (separate interpreter context)
for form, b in (('c', 'if {$mode == 1} { log local0. one }'), ('t', 'log local0. "mode=$mode"')):
    emit('c141b_ruleinit_%s' % form, when('RULE_INIT', 'set mode 1') + when('HTTP_REQUEST', b), shape='rule_init_local', form='cond' if form == 'c' else 'twin',
         twin='c141b_ruleinit_t', var='mode', note='expect W210 on B read (RULE_INIT locals do not reach connection events)')
for form, b in (('c', 'if {$mode == 1} { log local0. one }'), ('t', 'log local0. "mode=$mode"')):
    emit('c141b_clientclosed_set_%s' % form, when('CLIENT_CLOSED', 'set mode 1') + when('HTTP_REQUEST', b), shape='closed_to_request', form='cond' if form == 'c' else 'twin',
         twin='c141b_clientclosed_set_t', var='mode', note='CLIENT_CLOSED is last; reading in HTTP_REQUEST should warn')

# interaction: same name set in A (never read) and read in a *proc* called from B: unrelated
for form, b in (('c', 'set mode 5\nif {$mode == 5} { log local0. one }'), ('t', 'set mode 5\nlog local0. "mode=$mode"')):
    emit('c141b_localoverride_%s' % form, when('CLIENT_ACCEPTED', 'set mode 1') + when('HTTP_REQUEST', b), shape='local_override', form='cond' if form == 'c' else 'twin',
         twin='c141b_localoverride_t', var='mode', note='B sets mode before reading: A write is dead, W211 on A expected (cond == twin)')

# set in a condition of A then read in B condition
for form, b in (('c', 'if {$mode == 1} { log local0. one }'), ('t', 'log local0. "mode=$mode"')):
    emit('c141b_setincond_A_%s' % form, when('CLIENT_ACCEPTED', 'if {[set mode [IP::client_addr]] ne ""} { log local0. a }') + when('HTTP_REQUEST', b), shape='set_in_cond_A',
         form='cond' if form == 'c' else 'twin', twin='c141b_setincond_A_t', var='mode', note='A defines mode inside a condition')

# static in loop/cond with CMP
for form, b in (('c', 'if {$static::hits > 3} { log local0. many }'), ('t', 'log local0. $static::hits')):
    emit('c141b_static_incr_%s' % form, when('RULE_INIT', 'set static::hits 0') + when('HTTP_REQUEST', 'incr static::hits\n' + b), shape='static_incr', form='cond' if form == 'c' else 'twin',
         twin='c141b_static_incr_t', var='static::hits', note='same-event local read after incr')

json.dump(M, open(os.path.join(OUT, 'manifest.json'), 'w'), indent=1, sort_keys=True)
print(len(M))
