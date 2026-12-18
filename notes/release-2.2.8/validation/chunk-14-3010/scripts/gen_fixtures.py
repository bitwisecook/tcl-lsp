#!/usr/bin/env python3
"""Generate iRules fixtures for the chunk-14 (#3010) validation.

Writes fixtures/<id>.irul and fixtures/manifest.json.

C141 fixtures: variable `mode` written in event A, read in event B inside some
branch-condition shape.  Every cond fixture has a *twin* (same program, the
condition read replaced by a statement read `log local0. "mode=$mode"`), which
the checker uses as the oracle: both forms must give the same W210/W211/W220/
IRULE4005 diagnostics (the statement read was already handled before the fix).

C149 fixtures: procs p/q and calls in argument substitutions; the manifest
records the expected set of procs reachable from events (call-graph callees of
`::when::*` or of procs reachable from them) and the expected O124 set.
"""
import json, os, itertools

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'fixtures')
os.makedirs(OUT, exist_ok=True)
for f in os.listdir(OUT):
    os.remove(os.path.join(OUT, f))
M = {}


def emit(fid, text, **meta):
    with open(os.path.join(OUT, fid + '.irul'), 'w') as fh:
        fh.write(text)
    M[fid] = meta


def when(ev, body):
    body = '\n'.join('    ' + l if l else l for l in body.split('\n'))
    return 'when %s {\n%s\n}\n' % (ev, body)


# ---------------------------------------------------------------- C141 ----
PAIRS = [
    ('CLIENT_ACCEPTED', 'HTTP_REQUEST'),
    ('HTTP_REQUEST', 'HTTP_RESPONSE'),
    ('CLIENT_ACCEPTED', 'SERVER_CONNECTED'),
    ('HTTP_REQUEST', 'SERVER_CONNECTED'),
]
STMT = 'log local0. "mode=$mode"'

# name -> (cond text in event B, statement twin text, class)
# class: import (A->B flow, no W210/W211/W220 about mode), warn (W210 expected)
SHAPES = {
    'if_eq':        ('if {$mode == 1} { log local0. one }', None),
    'if_bare':      ('if {$mode} { log local0. one }', None),
    'if_not':       ('if {!$mode} { log local0. one }', None),
    'if_braced':    ('if {${mode} == 1} { log local0. one }', None),
    'if_quoted':    ('if "$mode == 1" { log local0. one }', None),
    'if_streq':     ('if {$mode eq "x"} { log local0. one }', None),
    'if_strne':     ('if {$mode ne "x"} { log local0. one }', None),
    'if_starts':    ('if {$mode starts_with "x"} { log local0. one }', None),
    'if_ends':      ('if {$mode ends_with "x"} { log local0. one }', None),
    'if_contains':  ('if {$mode contains "x"} { log local0. one }', None),
    'if_equals':    ('if {$mode equals "x"} { log local0. one }', None),
    'if_glob':      ('if {$mode matches_glob "x*"} { log local0. one }', None),
    'if_matches_regex': ('if {$mode matches_regex "^x"} { log local0. one }', None),
    'if_in':        ('if {$mode in {a b}} { log local0. one }', None),
    'if_rhs':       ('if {[HTTP::uri] eq $mode} { log local0. one }', None),
    'if_and':       ('if {$mode && [IP::client_addr] ne ""} { log local0. one }', None),
    'if_or_local':  ('set other [IP::client_addr]\nif {$other eq "1" || $mode == 2} { log local0. one }', None),
    'if_quoted_eq': ('if {"$mode" eq "1"} { log local0. one }', None),
    'elseif':       ('set x [IP::client_addr]\nif {$x eq "1"} { log local0. a } elseif {$mode == 1} { log local0. b }', None),
    'elseif_chain': ('set x [IP::client_addr]\nif {$x eq "1"} { log local0. a } elseif {$x eq "2"} { log local0. b } elseif {$mode} { log local0. c } else { log local0. d }', None),
    'nested_if':    ('if {[IP::client_addr] ne ""} {\n    if {$mode} { log local0. one }\n}', None),
    'nested_if3':   ('if {[IP::client_addr] ne ""} {\n    if {[TCP::client_port] > 0} {\n        if {$mode == 1} { log local0. one }\n    }\n}', None),
    'if_in_cmdsub': ('if {[expr {$mode}]} { log local0. one }', None),
    'if_strmatch':  ('if {[string match "a*" $mode]} { log local0. one }', None),
    'if_strlen':    ('if {[string length $mode] > 2} { log local0. one }', None),
    'if_llength':   ('if {[llength $mode] > 0} { log local0. one }', None),
    'if_lindex':    ('if {[lindex $mode 0] eq "a"} { log local0. one }', None),
    'if_header':    ('if {[HTTP::header value $mode] eq ""} { log local0. one }', None),
    'if_catch':     ('if {[catch {expr {$mode}}]} { log local0. one }', None),
    'if_class':     ('if {[class match $mode equals dg]} { log local0. one }', None),
    'if_ternary':   ('if {($mode ? 1 : 0)} { log local0. one }', None),
    'if_ternary_in':('if {[expr {$mode ? 1 : 0}]} { log local0. one }', None),
    'switch_exact': ('switch -exact -- $mode { 1 { log local0. a } default { log local0. b } }', None),
    'switch_plain': ('switch $mode { 1 { log local0. a } default { log local0. b } }', None),
    'switch_glob':  ('switch -glob -- $mode { "a*" { log local0. a } default { log local0. b } }', None),
    'switch_regexp':('switch -regexp -- $mode { "^a" { log local0. a } default { log local0. b } }', None),
    'switch_cmdsub':('switch -- [string tolower $mode] { a { log local0. a } default { log local0. b } }', None),
    'switch_nobody_sub': ('switch -glob -- [HTTP::uri] [list "$mode*" { log local0. a } default { log local0. b }]', None),
    'while_lt':     ('set n 0\nwhile {$mode > $n} { incr n }', None),
    'while_incr':   ('while {[incr mode] < 3} { log local0. loop }', None),
    'for_lt':       ('for {set i 0} {$i < $mode} {incr i} { log local0. loop }', None),
    'expr_set':     ('set r [expr {$mode > 1}]\nlog local0. $r', None),
    'expr_ternary': ('set r [expr {$mode ? "a" : "b"}]\nlog local0. $r', None),
    'expr_cmp_ternary': ('set r [expr {$mode == 1 ? "a" : "b"}]\nlog local0. $r', None),
    'proc_cond':    ('proc check {m} { return [expr {$m == 1}] }\nXXX', None),  # handled specially
    'exists_guard': ('if {[info exists mode] && $mode} { log local0. one }', None),
    'exists_only':  ('if {[info exists mode]} { log local0. one }', None),
    'not_exists':   ('if {![info exists mode]} { log local0. one }', None),
}
# shapes with their own twin text
TWIN_OVERRIDE = {
    'if_or_local': 'set other [IP::client_addr]\nlog local0. "$other $mode"',
    'elseif': 'set x [IP::client_addr]\nlog local0. "$x $mode"',
    'elseif_chain': 'set x [IP::client_addr]\nlog local0. "$x $mode"',
    'while_lt': 'set n 0\nlog local0. "$n $mode"',
    'expr_set': STMT, 'expr_ternary': STMT, 'expr_cmp_ternary': STMT,
    'while_incr': 'incr mode\nlog local0. $mode',
    'for_lt': STMT,
    'exists_only': 'if {[info exists mode]} { log local0. one }',
    'not_exists': 'if {![info exists mode]} { log local0. one }',
    'exists_guard': 'if {[info exists mode]} { log local0. "mode=$mode" }',
}
# classification for the *twin-comparison* is automatic; the explicit expectation:
# exists_* shapes: an existence test is not a read-before-set -> no W210 either way.

for sname, (cond, _) in SHAPES.items():
    if sname == 'proc_cond':
        continue
    for pi, (A, B) in enumerate(PAIRS):
        if sname not in ('if_eq', 'if_bare', 'switch_glob', 'while_lt', 'expr_set') and pi not in (0, 1):
            continue  # most shapes: two event pairs; core shapes: all four
        for tail in (False, True):
            # tail: B overwrites mode after the read, so A's set is only useful through the condition
            if tail and sname not in ('if_eq', 'switch_glob', 'while_lt', 'if_strmatch', 'if_streq', 'if_ternary', 'exists_guard', 'elseif', 'nested_if'):
                continue
            a = when(A, 'set mode 1')
            tw = TWIN_OVERRIDE.get(sname, STMT)
            for form, text in (('c', cond), ('t', tw)):
                b = text + ('\nset mode 2' if tail else '')
                src = a + when(B, b)
                fid = 'c141_%s_%d%s_%s' % (sname, pi, 't' if tail else '', form)
                emit(fid, src, family='c141', shape=sname, form='cond' if form == 'c' else 'twin',
                     twin='c141_%s_%d%s_t' % (sname, pi, 't' if tail else ''), var='mode',
                     expect='exists' if sname in ('exists_only', 'not_exists') else 'import')

# proc called from the condition
for pi, (A, B) in enumerate(PAIRS[:2]):
    for form, b in (('c', 'if {[call check $mode]} { log local0. one }'), ('t', 'log local0. [call check $mode]')):
        src = 'proc check {m} { return [expr {$m == 1}] }\n' + when(A, 'set mode 1') + when(B, b)
        fid = 'c141_proc_cond_%d_%s' % (pi, form)
        emit(fid, src, family='c141', shape='proc_cond', form='cond' if form == 'c' else 'twin',
             twin='c141_proc_cond_%d_t' % pi, var='mode', expect='import')

# globals / ::
for pi, (A, B) in enumerate(PAIRS[:2]):
    for form, b in (('c', 'if {$::mode == 1} { log local0. one }'), ('t', 'log local0. "mode=$::mode"')):
        src = when(A, 'set ::mode 1') + when(B, b)
        emit('c141_global_%d_%s' % (pi, form), src, family='c141', shape='global', form='cond' if form == 'c' else 'twin',
             twin='c141_global_%d_t' % pi, var='mode', expect='import')
    for form, b in (('c', 'if {$::mode == 1} { log local0. one }'), ('t', 'log local0. "mode=$::mode"')):
        src = when(A, 'set mode 1') + when(B, b)
        emit('c141_globalread_%d_%s' % (pi, form), src, family='c141', shape='globalread', form='cond' if form == 'c' else 'twin',
             twin='c141_globalread_%d_t' % pi, var='mode', expect='import')

# arrays
for pi, (A, B) in enumerate(PAIRS[:2]):
    for form, b in (('c', 'if {$mode(a) eq "x"} { log local0. one }'), ('t', 'log local0. "$mode(a)"')):
        emit('c141_array_%d_%s' % (pi, form), when(A, 'set mode(a) x') + when(B, b), family='c141', shape='array',
             form='cond' if form == 'c' else 'twin', twin='c141_array_%d_t' % pi, var='mode', expect='import')
    for form, b in (('c', 'set k a\nif {$mode($k) eq "x"} { log local0. one }'), ('t', 'set k a\nlog local0. "$mode($k)"')):
        emit('c141_arrayvar_%d_%s' % (pi, form), when(A, 'set mode(a) x') + when(B, b), family='c141', shape='arrayvar',
             form='cond' if form == 'c' else 'twin', twin='c141_arrayvar_%d_t' % pi, var='mode', expect='import')

# dict
for form, b in (('c', 'if {[dict exists $mode k]} { log local0. one }'), ('t', 'log local0. [dict exists $mode k]')):
    emit('c141_dict_%s' % form, when('CLIENT_ACCEPTED', 'set mode [dict create k v]') + when('HTTP_REQUEST', b), family='c141',
         shape='dict', form='cond' if form == 'c' else 'twin', twin='c141_dict_t', var='mode', expect='import')

# static:: (set in RULE_INIT -> read later; set in HTTP_REQUEST -> read in HTTP_RESPONSE = racy)
for sname, A, B, setter in (('static_init', 'RULE_INIT', 'HTTP_REQUEST', 'set static::mode 1'),
                            ('static_racy', 'HTTP_REQUEST', 'HTTP_RESPONSE', 'set static::mode 1'),
                            ('static_init_resp', 'RULE_INIT', 'HTTP_RESPONSE', 'set static::mode 1')):
    for cn, cond, tw in (('eq', 'if {$static::mode == 1} { log local0. one }', 'log local0. "mode=$static::mode"'),
                         ('bare', 'if {$static::mode} { log local0. one }', 'log local0. "mode=$static::mode"'),
                         ('switch', 'switch -- $static::mode { 1 { log local0. a } default { } }', 'log local0. "mode=$static::mode"'),
                         ('strmatch', 'if {[string match a* $static::mode]} { log local0. one }', 'log local0. "mode=$static::mode"')):
        for form, b in (('c', cond), ('t', tw)):
            emit('c141_%s_%s_%s' % (sname, cn, form), when(A, setter) + when(B, b), family='c141', shape=sname + '_' + cn,
                 form='cond' if form == 'c' else 'twin', twin='c141_%s_%s_t' % (sname, cn), var='static::mode', expect='static')

# table variables: key var read in condition, table read
for pi, (A, B) in enumerate(PAIRS[:2]):
    for form, b in (('c', 'if {[table lookup $key] eq ""} { table set $key 1 }'), ('t', 'log local0. [table lookup $key]')):
        emit('c141_table_%d_%s' % (pi, form), when(A, 'set key [IP::client_addr]') + when(B, b), family='c141', shape='table',
             form='cond' if form == 'c' else 'twin', twin='c141_table_%d_t' % pi, var='key', expect='import')
    # table content only: no variable crossing events -> var must stay quiet and no flow
    emit('c141_tableonly_%d' % pi, when(A, 'table set k 1') + when(B, 'if {[table lookup k] == 1} { log local0. one }'),
         family='c141', shape='tableonly', form='single', var='k', expect='none')

# conditional set in A
for pi, (A, B) in enumerate(PAIRS[:2]):
    for form, b in (('c', 'if {$mode} { log local0. one }'), ('t', STMT)):
        emit('c141_condset_%d_%s' % (pi, form), when(A, 'if {[IP::client_addr] eq "1.1.1.1"} { set mode 1 }') + when(B, b),
             family='c141', shape='condset', form='cond' if form == 'c' else 'twin', twin='c141_condset_%d_t' % pi, var='mode', expect='import')
    # conditional set in B before the condition (join block)
    for form, b in (('c', 'if {[IP::client_addr] eq "1.1.1.1"} { set mode 1 }\nif {$mode} { log local0. one }'),
                    ('t', 'if {[IP::client_addr] eq "1.1.1.1"} { set mode 1 }\n' + STMT)):
        emit('c141_condsetB_%d_%s' % (pi, form), when(A, 'set mode 0') + when(B, b), family='c141', shape='condsetB',
             form='cond' if form == 'c' else 'twin', twin='c141_condsetB_%d_t' % pi, var='mode', expect='import')
        emit('c141_condsetB_noA_%d_%s' % (pi, form), when(B, b), family='c141', shape='condsetB_noA',
             form='cond' if form == 'c' else 'twin', twin='c141_condsetB_noA_%d_t' % pi, var='mode', expect='warn_or_same')

# unset in between / after / before
for form, b in (('c', 'if {$mode} { log local0. one }'), ('t', STMT)):
    emit('c141_unset_between_%s' % form, when('CLIENT_ACCEPTED', 'set mode 1') + when('HTTP_REQUEST', 'unset mode') + when('HTTP_RESPONSE', b),
         family='c141', shape='unset_between', form='cond' if form == 'c' else 'twin', twin='c141_unset_between_t', var='mode', expect='same_as_twin')
    emit('c141_unset_after_%s' % form, when('CLIENT_ACCEPTED', 'set mode 1\nunset mode') + when('HTTP_REQUEST', b),
         family='c141', shape='unset_after', form='cond' if form == 'c' else 'twin', twin='c141_unset_after_t', var='mode', expect='same_as_twin')
    emit('c141_unset_before_%s' % form, when('CLIENT_ACCEPTED', 'set mode 1') + when('HTTP_REQUEST', 'unset mode\n' + b),
         family='c141', shape='unset_before', form='cond' if form == 'c' else 'twin', twin='c141_unset_before_t', var='mode', expect='same_as_twin')
    emit('c141_unset_mid_other_%s' % form, when('CLIENT_ACCEPTED', 'set mode 1\nset keep 1') + when('HTTP_REQUEST', 'unset keep') + when('HTTP_RESPONSE', b),
         family='c141', shape='unset_other', form='cond' if form == 'c' else 'twin', twin='c141_unset_mid_other_t', var='mode', expect='import')

# set only in a later event / never set / set after in same event
for pi, (A, B) in enumerate(PAIRS[:2]):
    for form, b in (('c', 'if {$mode == 1} { log local0. one }'), ('t', STMT)):
        emit('c141_later_%d_%s' % (pi, form), when(A, b) + when(B, 'set mode 1'),
             family='c141', shape='later_only', form='cond' if form == 'c' else 'twin', twin='c141_later_%d_t' % pi, var='mode', expect='warn')
        emit('c141_never_%d_%s' % (pi, form), when(B, b), family='c141', shape='never_set', form='cond' if form == 'c' else 'twin',
             twin='c141_never_%d_t' % pi, var='mode', expect='warn')
        emit('c141_afterread_%d_%s' % (pi, form), when(B, b + '\nset mode 1'), family='c141', shape='set_after_read_same_event',
             form='cond' if form == 'c' else 'twin', twin='c141_afterread_%d_t' % pi, var='mode', expect='warn')
        emit('c141_same_%d_%s' % (pi, form), when(B, 'set mode 1\n' + b), family='c141', shape='same_event', form='cond' if form == 'c' else 'twin',
             twin='c141_same_%d_t' % pi, var='mode', expect='quiet')
        emit('c141_samebefore_A_%d_%s' % (pi, form), when(A, 'set mode 1') + when(B, 'set mode 3\n' + b), family='c141', shape='same_event_overrides',
             form='cond' if form == 'c' else 'twin', twin='c141_samebefore_A_%d_t' % pi, var='mode', expect='same_as_twin')

# events that may not fire
for A, B in (('HTTP_RESPONSE', 'CLIENT_CLOSED'), ('HTTP_REQUEST', 'CLIENT_CLOSED'), ('CLIENT_ACCEPTED', 'CLIENT_CLOSED'),
             ('CLIENT_CLOSED', 'HTTP_REQUEST'), ('HTTP_RESPONSE', 'HTTP_REQUEST'), ('SERVER_CONNECTED', 'HTTP_RESPONSE'),
             ('LB_SELECTED', 'HTTP_RESPONSE'), ('CLIENT_DATA', 'SERVER_DATA'), ('RULE_INIT', 'CLIENT_ACCEPTED'),
             ('HTTP_REQUEST', 'HTTP_REQUEST_DATA'), ('HTTP_RESPONSE', 'HTTP_RESPONSE_DATA'), ('CLIENTSSL_HANDSHAKE', 'HTTP_REQUEST'),
             ('HTTP_REQUEST', 'CLIENT_CLOSED')):
    for form, b in (('c', 'if {$mode == 1} { log local0. one }'), ('t', STMT)):
        fid = 'c141_ev_%s__%s_%s' % (A, B, form)
        emit(fid, when(A, 'set mode 1') + when(B, b), family='c141', shape='events_%s_%s' % (A, B), form='cond' if form == 'c' else 'twin',
             twin='c141_ev_%s__%s_t' % (A, B), var='mode', expect='same_as_twin')

# multi-handler same event
for form, b in (('c', 'if {$mode} { log local0. one }'), ('t', STMT)):
    emit('c141_multi_handler_%s' % form, when('CLIENT_ACCEPTED', 'set mode 1') + when('HTTP_REQUEST', 'set z 1') + when('HTTP_REQUEST', b),
         family='c141', shape='multi_handler', form='cond' if form == 'c' else 'twin', twin='c141_multi_handler_t', var='mode', expect='import')
    emit('c141_multi_set_%s' % form, when('HTTP_REQUEST', 'set mode 1') + when('HTTP_REQUEST', b),
         family='c141', shape='multi_handler_set_read', form='cond' if form == 'c' else 'twin', twin='c141_multi_set_t', var='mode', expect='same_as_twin')

# three events chain, read in the middle and the last
for form, b in (('c', 'if {$mode == 1} { log local0. one }'), ('t', STMT)):
    emit('c141_chain3_%s' % form, when('CLIENT_ACCEPTED', 'set mode 1') + when('HTTP_REQUEST', b) + when('HTTP_RESPONSE', b),
         family='c141', shape='chain3_two_readers', form='cond' if form == 'c' else 'twin', twin='c141_chain3_t', var='mode', expect='import')
    emit('c141_chain_rewrite_%s' % form, when('CLIENT_ACCEPTED', 'set mode 1') + when('HTTP_REQUEST', b + '\nset mode 2') + when('HTTP_RESPONSE', b),
         family='c141', shape='chain_rewrite', form='cond' if form == 'c' else 'twin', twin='c141_chain_rewrite_t', var='mode', expect='import')

# read in cond, then used inside proc (for W220/proc boundaries)
for form, b in (('c', 'if {$mode} { call show $mode }'), ('t', 'call show $mode')):
    emit('c141_viaproc_%s' % form, 'proc show {m} { log local0. $m }\n' + when('CLIENT_ACCEPTED', 'set mode 1') + when('HTTP_REQUEST', b),
         family='c141', shape='cond_plus_proc_use', form='cond' if form == 'c' else 'twin', twin='c141_viaproc_t', var='mode', expect='import')

# condition inside a proc body invoked from an event (not a when body)
emit('c141_in_proc_c', 'proc gate {} { if {$mode} { return 1 } ; return 0 }\n' + when('CLIENT_ACCEPTED', 'set mode 1') + when('HTTP_REQUEST', 'if {[call gate]} { log local0. one }'),
     family='c141', shape='cond_in_proc', form='cond', twin='c141_in_proc_t', var='mode', expect='same_as_twin')
emit('c141_in_proc_t', 'proc gate {} { log local0. $mode; return 0 }\n' + when('CLIENT_ACCEPTED', 'set mode 1') + when('HTTP_REQUEST', 'if {[call gate]} { log local0. one }'),
     family='c141', shape='cond_in_proc', form='twin', twin='c141_in_proc_t', var='mode', expect='same_as_twin')

# multiple variables / unrelated variable name collisions
for form, b in (('c', 'if {$mode == 1 && $lvl > 2 && $z} { log local0. one }'), ('t', 'log local0. "$mode $lvl $z"')):
    emit('c141_multivar_%s' % form, when('CLIENT_ACCEPTED', 'set mode 1\nset lvl 3\nset z 1') + when('HTTP_REQUEST', b),
         family='c141', shape='multivar', form='cond' if form == 'c' else 'twin', twin='c141_multivar_t', var='mode', expect='import')
    emit('c141_partial_%s' % form, when('CLIENT_ACCEPTED', 'set mode 1\nset lvl 3') + when('HTTP_REQUEST', 'set lvl 4\n' + b.replace(' && $z', '').replace(' $z', '')),
         family='c141', shape='partial_local', form='cond' if form == 'c' else 'twin', twin='c141_partial_t', var='mode', expect='import')

# long / odd names
for nm in ('Mode_1', 'a', 'x_y_z', 'm0'):
    for form, b in (('c', 'if {$%s} { log local0. one }' % nm), ('t', 'log local0. "$%s"' % nm)):
        emit('c141_name_%s_%s' % (nm, form), when('CLIENT_ACCEPTED', 'set %s 1' % nm) + when('HTTP_REQUEST', b), family='c141',
             shape='name_' + nm, form='cond' if form == 'c' else 'twin', twin='c141_name_%s_t' % nm, var=nm, expect='import')

# ---------------------------------------------------------------- C149 ----
HDR = 'proc p {{a ""}} { return $a }\nproc q {{a ""}} { return $a }\n'


def c149(fid, body, hdr=HDR, ev='HTTP_REQUEST', live=('p',), dead=('q',), note='', extra=''):
    emit(fid, hdr + extra + when(ev, body), family='c149', live=sorted(live), dead=sorted(dead), note=note)


c149('c149_a01_plain', 'log local0. [call p]')
c149('c149_a02_arg', 'log local0. [call p [HTTP::uri]]')
c149('c149_a03_hdrinsert', 'HTTP::header insert X-A [call p]')
c149('c149_a04_both_nested', 'HTTP::header insert X-A [call p [HTTP::header value [call q]]]', live=('p', 'q'), dead=())
c149('c149_a05_wrapped', 'log local0. [string toupper [call p]]')
c149('c149_a06_quoted', 'log local0. "[call p]"')
c149('c149_a07_quoted_mixed', 'log local0. "x [call p] y"')
c149('c149_a08_braced_literal', 'log local0. {[call p]}', live=(), dead=('p', 'q'), note='braced: no call')
c149('c149_a09_nested_call_arg', 'log local0. [call p [call q]]', live=('p', 'q'), dead=())
c149('c149_a10_adjacent', 'log local0. [call p][call q]', live=('p', 'q'), dead=())
c149('c149_a11_respond', 'HTTP::respond 200 content [call p] Content-Type [call q]', live=('p', 'q'), dead=())
c149('c149_a12_assigned_ctl', 'set v [call p]\nlog local0. $v')
c149('c149_a13_lappend', 'lappend l [call p]')
c149('c149_a14_incr', 'set n 0\nincr n [call p]')
c149('c149_a15_table', 'table set k [call p]')
c149('c149_a16_list', 'log local0. [list [call p] [call q]]', live=('p', 'q'), dead=())
c149('c149_a17_stringmap', 'set s abc\nlog local0. [string map [list a [call p]] $s]')
c149('c149_a18_if_cond_ctl', 'if {[call p]} { log local0. x }')
c149('c149_a19_switch_subject', 'switch [call p] { a { log local0. a } default { } }')
c149('c149_a20_while_cond', 'while {[call p]} { break }')
c149('c149_a21_foreach', 'foreach x [call p] { log local0. $x }')
c149('c149_a22_return', 'return [call p]')
c149('c149_a23_catch_body', 'catch { log local0. [call p] } err')
c149('c149_a24_escaped', 'log local0. "\\[call p\\]"', live=(), dead=('p', 'q'), note='escaped brackets: no call')
c149('c149_a25_inner_braced', 'log local0. [string length {[call p]}]', live=(), dead=('p', 'q'), note='inner braced: no call')
c149('c149_a26_subst_braced', 'log local0. [subst {[call p]}]', note='subst evaluates: real call (informational)')
c149('c149_a27_var_only', 'set p x\nlog local0. $p', live=(), dead=('p', 'q'))
c149('c149_a28_set_p', 'set p x\nlog local0. [set p]', live=(), dead=('p', 'q'))
c149('c149_a29_strlen_p', 'log local0. [string length p]', live=(), dead=('p', 'q'))
c149('c149_a30_braced_var', 'set p x\nlog local0. "${p}"', live=(), dead=('p', 'q'))
c149('c149_a31_expr_var', 'set p 1\nlog local0. [expr {$p + 1}]', live=(), dead=('p', 'q'))
c149('c149_a32_expr_call', 'log local0. [expr {[call p] + 1}]')
c149('c149_a33_hdr_value_call', 'log local0. [HTTP::header value [call p]]')
c149('c149_a34_dynamic', 'set name p\nlog local0. [call $name]', live=(), dead=('p', 'q'), note='dynamic target unknowable (informational)')
c149('c149_a35_deep', 'log local0. [string cat [string cat [string cat [string cat [call p]]]]]')
c149('c149_a36_chain_assigned', 'proc r1 {} { set v [call p]; return $v }\nlog local0. [call r1]'.replace('proc r1 {} { set v [call p]; return $v }\n', ''),
     hdr=HDR + 'proc r1 {} { set v [call p]; return $v }\n', live=('p', 'r1'), dead=('q',))
c149('c149_a37_chain_argsubst', 'log local0. [call r1]', hdr=HDR + 'proc r1 {} { log local0. [call p] }\n', live=('p', 'r1'), dead=('q',))
c149('c149_a38_chain_argsubst_ret', 'set v [call r1]', hdr=HDR + 'proc r1 {} { return [string toupper [call p]] }\n', live=('p', 'r1'), dead=('q',))
c149('c149_a39_chain_ev_argsubst', 'log local0. [call r1]', hdr=HDR + 'proc r1 {} { return [string toupper [call p]] }\n', live=('p', 'r1'), dead=('q',))
c149('c149_a40_self_rec_called', 'call rec 3', hdr=HDR + 'proc rec {n} { if {$n > 0} { log local0. [call rec [expr {$n - 1}]] } }\n', live=('rec',), dead=('p', 'q'))
c149('c149_a41_self_rec_called_arg', 'log local0. [call rec 3]', hdr=HDR + 'proc rec {n} { if {$n > 0} { log local0. [call rec [expr {$n - 1}]] }; return $n }\n', live=('rec',), dead=('p', 'q'))
c149('c149_a42_self_rec_uncalled', 'log local0. x', hdr=HDR + 'proc rec {n} { if {$n > 0} { log local0. [call rec [expr {$n - 1}]] } }\n', live=(), dead=('p', 'q', 'rec'))
c149('c149_a43_mutual_called', 'call ping 3', hdr=HDR + 'proc ping {n} { if {$n > 0} { log local0. [call pong [expr {$n - 1}]] } }\nproc pong {n} { if {$n > 0} { log local0. [call ping [expr {$n - 1}]] } }\n', live=('ping', 'pong'), dead=('p', 'q'))
c149('c149_a44_mutual_uncalled', 'log local0. x', hdr=HDR + 'proc ping {n} { if {$n > 0} { log local0. [call pong [expr {$n - 1}]] } }\nproc pong {n} { if {$n > 0} { log local0. [call ping [expr {$n - 1}]] } }\n', live=(), dead=('p', 'q', 'ping', 'pong'))
c149('c149_a45_mutual_via_argsubst', 'log local0. [call ping 3]', hdr=HDR + 'proc ping {n} { return [call pong $n] }\nproc pong {n} { if {$n > 0} { log local0. [call ping [expr {$n - 1}]] }; return $n }\n', live=('ping', 'pong'), dead=('p', 'q'))
c149('c149_a46_mutual_assigned', 'set r [call ping 3]', hdr=HDR + 'proc ping {n} { set r [call pong $n]; return $r }\nproc pong {n} { if {$n > 0} { set r [call ping [expr {$n - 1}]] }; return $n }\n', live=('ping', 'pong'), dead=('p', 'q'))
c149('c149_a47_ns_form', 'log local0. [call ns::p]', hdr='proc ns::p {} { return 1 }\nproc q {} { return 2 }\n', live=('ns::p',), dead=('q',), note='iRules proc with ns:: name')
c149('c149_a48_ns_abs', 'log local0. [call ::ns::p]', hdr='proc ::ns::p {} { return 1 }\nproc q {} { return 2 }\n', live=('ns::p',), dead=('q',), note='absolute name')
c149('c149_a49_ns_assigned', 'set v [call ns::p]', hdr='proc ns::p {} { return 1 }\nproc q {} { return 2 }\n', live=('ns::p',), dead=('q',))
c149('c149_a50_ns_nested_call', 'log local0. [call ns::p [call ns::q]]', hdr='proc ns::p {a} { return 1 }\nproc ns::q {} { return 2 }\n', live=('ns::p', 'ns::q'), dead=())
c149('c149_a51_prefix_name', 'log local0. [call p]', hdr=HDR + 'proc pp {} { return 1 }\n', live=('p',), dead=('q', 'pp'))
c149('c149_a52_two_events', 'log local0. [call p]', extra=when('HTTP_RESPONSE', 'log local0. [call q]'), live=('p', 'q'), dead=())
c149('c149_a53_rule_init', 'log local0. [call p]', ev='RULE_INIT')
c149('c149_a54_dead_caller', 'log local0. x', hdr=HDR + 'proc dead {} { log local0. [call p] }\n', live=(), dead=('p', 'q', 'dead'), note='p reachable only from an uncalled proc')
c149('c149_a55_dead_caller_assigned', 'log local0. x', hdr=HDR + 'proc dead {} { set v [call p]; return $v }\n', live=(), dead=('p', 'q', 'dead'), note='control')
c149('c149_a56_expand', 'log local0. {*}[list [call p]]')
c149('c149_a57_in_html', 'HTTP::respond 200 content "<p>[call p]</p>"')
c149('c149_a58_format', 'log local0. [format "%s" [call p]]')
c149('c149_a59_md5', 'log local0. [md5 [call p]]')
c149('c149_a60_in_if_body', 'if {[HTTP::uri] eq "/"} { log local0. [call p] }')
c149('c149_a61_in_switch_arm', 'switch -glob [HTTP::uri] { "/a*" { log local0. [call p] } default { log local0. [call q] } }', live=('p', 'q'), dead=())
c149('c149_a62_in_foreach_body', 'foreach i {1 2} { log local0. [call p] }')
c149('c149_a63_in_for_step', 'for {set i 0} {$i < 2} {incr i [call p]} { }')
c149('c149_a64_nested_quotes', 'log local0. "a [string map {x y} [call p]] b"')
c149('c149_a65_braced_arg_in_call', 'log local0. [call p {x y}]')
# off-by-one probes on the braced-literal index
c149('c149_a66_braced_first', 'log local0. {[call q]} [call p]', live=('p',), dead=('q',), note='braced arg0 holds q; real subst in arg1 holds p')
c149('c149_a67_braced_second', 'log local0. [call p] {[call q]}', live=('p',), dead=('q',), note='real subst arg0; braced arg1')
c149('c149_a68_braced_mid', 'HTTP::respond 200 content {[call q]} X-A [call p]', live=('p',), dead=('q',))
c149('c149_a69_braced_alt', 'HTTP::respond 200 content [call p] X-A {[call q]} X-B [call p]', live=('p',), dead=('q',))
c149('c149_a70_braced_then_both', 'log local0. {[call p]} [call q] {[call p]}', live=('q',), dead=('p',))
c149('c149_a71_quoted_literal_braces_in_quotes', 'log local0. "{[call p]}"', live=('p',), dead=('q',), note='braces inside quotes do not quote; substitution happens')
c149('c149_a72_braced_not_arg_command', 'log {local0.} [call p]', live=('p',), dead=('q',))
c149('c149_a73_continuation', 'log local0. \\\n    [call p]')
c149('c149_a74_semicolon', 'log local0. x; log local0. [call p]')
c149('c149_a75_trailing_comment', 'log local0. [call p] ;# [call q]', live=('p',), dead=('q',))
c149('c149_a76_comment_line', '# log local0. [call q]\nlog local0. [call p]', live=('p',), dead=('q',))
c149('c149_a77_bracket_in_string_arg', 'log local0. "[string length "a]b"]"', live=(), dead=('p', 'q'), note='no call at all (fixture bug fixed in review)')
c149('c149_a78_var_then_call', 'set p 1\nlog local0. $p[call q]', live=('q',), dead=('p',), note='var p and call q; p is a var not a proc call')
c149('c149_a79_call_name_var_suffix', 'set s 1\nlog local0. [call p$s]', live=(), dead=('p', 'q'), note='dynamic: informational')
c149('c149_a80_no_call_keyword', 'log local0. [p]', live=('p',), dead=('q',), note='iRules requires call; direct invocation (informational)')
c149('c149_a81_dollar_bracket', 'set l [list 1 2]\nlog local0. [lindex $l [call p]]')
c149('c149_a82_array_index', 'set a(0) x\nlog local0. $a([call p])', note='command substitution inside array index (informational)')
c149('c149_a83_clientside', 'HTTP::header insert X-A [call p]', ev='CLIENT_ACCEPTED')
c149('c149_a84_http_response', 'HTTP::header insert X-A [call p]', ev='HTTP_RESPONSE')
c149('c149_a85_commandname_subst', 'set cmd log\n$cmd local0. [call p]')
c149('c149_a86_uncalled_ctl', 'log local0. [HTTP::uri]', live=(), dead=('p', 'q'))
c149('c149_a87_two_calls_same_line', 'log local0. [call p] [call p] [call q]', live=('p', 'q'), dead=())
c149('c149_a88_proc_param_default_call', 'log local0. x', hdr='proc d {{a "[call p]"}} { return $a }\nproc p {} { return 1 }\n', live=(), dead=('d', 'p'), note='default arg string, not a call')
c149('c149_a89_proc_body_argsubst_only', 'call r1', hdr=HDR + 'proc r1 {} { log local0. [call p] ; log local0. [call q] }\n', live=('p', 'q', 'r1'), dead=())
c149('c149_a90_deep_chain', 'log local0. [call r1]', hdr=HDR + 'proc r3 {} { return [call p] }\nproc r2 {} { log local0. [call r3] }\nproc r1 {} { log local0. [call r2] }\n', live=('p', 'r1', 'r2', 'r3'), dead=('q',))
c149('c149_a91_deep_chain_assign', 'set v [call r1]', hdr=HDR + 'proc r3 {} { return [call p] }\nproc r2 {} { set x [call r3]; return $x }\nproc r1 {} { set y [call r2]; return $y }\n', live=('p', 'r1', 'r2', 'r3'), dead=('q',))

# scale / timing
n = 150
emit('c149_t01_deep_nest', HDR + when('HTTP_REQUEST', 'log local0. ' + '[string cat ' * n + '[call p]' + ']' * n), family='c149', live=['p'], dead=['q'], note='nesting depth %d' % n)
emit('c149_t02_many_args', HDR + when('HTTP_REQUEST', 'log local0. ' + ' '.join('[call p %d]' % i for i in range(400))), family='c149', live=['p'], dead=['q'], note='400 args')
emit('c149_t03_many_stmts', HDR + when('HTTP_REQUEST', '\n'.join('log local0. [call p %d]' % i for i in range(400))), family='c149', live=['p'], dead=['q'], note='400 statements')
emit('c149_t04_wide_procs', ''.join('proc w%d {} { return [call w%d] }\n' % (i, i + 1) for i in range(60)) + 'proc w60 {} { return 1 }\n' + when('HTTP_REQUEST', 'log local0. [call w0]'),
     family='c149', live=['w%d' % i for i in range(61)], dead=[], note='60-deep chain through return [call]')
emit('c149_t05_cond_wide', when('CLIENT_ACCEPTED', '\n'.join('set v%d %d' % (i, i) for i in range(80))) + when('HTTP_REQUEST', 'if {' + ' && '.join('$v%d' % i for i in range(80)) + '} { log local0. x }'),
     family='c141', shape='wide_cond', form='cond', twin=None, var='v0', expect='import', note='80 variables in one condition')
emit('c141_t06_many_branches', when('CLIENT_ACCEPTED', 'set mode 1') + when('HTTP_REQUEST', '\n'.join('if {$mode == %d} { log local0. %d }' % (i, i) for i in range(300))),
     family='c141', shape='many_branches', form='cond', twin=None, var='mode', expect='import', note='300 conditions')
emit('c141_t07_deep_nested_if', when('CLIENT_ACCEPTED', 'set mode 1') + when('HTTP_REQUEST', 'if {$mode} {\n' * 40 + 'log local0. x\n' + '}\n' * 40),
     family='c141', shape='deep_if', form='cond', twin=None, var='mode', expect='import', note='40 nested ifs')

json.dump(M, open(os.path.join(OUT, 'manifest.json'), 'w'), indent=1, sort_keys=True)
print(len(M), 'fixtures;', sum(1 for v in M.values() if v['family'] == 'c141'), 'c141;', sum(1 for v in M.values() if v['family'] == 'c149'), 'c149')
