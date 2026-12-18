#!/usr/bin/env python3
"""Generate W230/W231/W232 differential fixtures around interval_bounds::argument_candidates."""
import random, os, json, itertools
D = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = f"{D}/fixtures/p2"
os.makedirs(OUT, exist_ok=True)
rnd = random.Random(2954)

STARTS = {            # how i gets its value before the statement
 'c5':   ('set i 5', 5),
 'c1':   ('set i 1', 1),
 'c0':   ('set i 0', 0),
 'loop5':('for {set i 0} {$i < 5} {incr i} {}', 5),
 'loop2':('for {set i 0} {$i < 2} {incr i} {}', 2),
}
# writes to i (or l): (text, new value of i or None, kind)
WRITES = {
 'set0':   '[set i 0]', 'set5': '[set i 5]', 'set1': '[set i 1]',
 'incrm4': '[incr i -4]', 'incr4': '[incr i 4]', 'incr1': '[incr i]',
 'append0':'[append i 0]',
 'lassign0':'[lassign {0} i]', 'lassign5':'[lassign {5} i]',
 'scan0':  '[scan 0 %d i]', 'scan5': '[scan 5 %d i]',
 'foreachi':'[foreach i {0} {}]',
 'setj':   '[set j 0]',                       # unrelated write: control
 'lappendl':'[lappend l d e]',                # list grows
 'setlnil':'[set l {}]', 'setlbig':'[set l {a b c d e f g}]',
 'readi':  '[set i]',                         # a read, not a write
}
KINDS = {
 'lindex': ('lindex $l {I}', 'W230'),
 'sindex': ('string index $s {I}', 'W232'),
}
IDX = {'$i': '$i', '${i}': '${i}', 'lit5': '5', 'lit1': '1', 'endm': 'end', 'expr': '[expr {$i + 0}]'}

def target(kind, idx, lit=None):
    if kind == 'lindex':
        lst = lit or '$l'
        return f'lindex {lst} {IDX[idx]}'
    return f'string index $s {IDX[idx]}'

def form(fm, T):
    return {
     'bare':    f'[{T}]',
     'braced':  '{[' + T + ']}',
     'quoted':  f'"[{T}]"',
     'quotedp': f'"x [{T}]"',
     'quoteds': f'"[{T}] y"',
     'suffix':  f'[{T}]x',
     'prefix':  f'x[{T}]',
     'nest1':   f'[list [{T}]]',
     'nest2':   f'[string length [{T}]]',
     'nest3':   f'[list [list [{T}]]]',
     'expand':  f'{{*}}[{T}]',
     'expandb': '{*}{[' + T + ']}',
     'escaped': '\\[' + T.replace(' ', '\\ ').replace('$', '\\$') + '\\]',
     'escquote':'"\\[' + T + ']"',
     'bracequote': '"{[' + T + ']}"',
     'lbrace':  '{x [' + T + ']}',
     'exprw':   '[expr {[' + T + '] eq {}}]',
    }[fm]

HOSTS = {  # name -> (prefix, variadic)
 'list': ('list', True), 'lappend': ('lappend out', True), 'puts': ('puts', True),
 'append': ('append acc', True), 'set': ('set x', False), 'slen': ('string length', False),
 'foreach': ('foreach x', False), 'format': ('format %s%s', True),
}

def stmt(host, words):
    p, var = HOSTS[host]
    ws = ' '.join(words)
    if host == 'foreach': return f'foreach x {ws} {{}}'
    if host == 'format':  return f'format %s%s {ws}' if len(words) > 1 else f'format %s {ws}'
    return f'{p} {ws}'

def wrap(ctx, body):
    if ctx == 'top':   return body
    if ctx == 'proc':  return 'proc p {} {\n' + body + '\n}\np\n'
    if ctx == 'if':    return 'if {1} {\n' + body + '\n}\n'
    if ctx == 'while': return 'set n 0\nwhile {$n < 1} {\nincr n\n' + body + '\n}\n'
    if ctx == 'foreachc': return 'foreach _ {x} {\n' + body + '\n}\n'
    if ctx == 'dead':  return 'set g 0\nif {$g} {\n' + body + '\n}\n'
    if ctx == 'catch': return 'catch {\n' + body + '\n}\n'
    raise KeyError(ctx)

SETUP_LS = 'set l {a b c}\nset s abc\nset out {}\nset acc {}\n'
fixtures = []
def add(name, body, meta):
    fixtures.append((name, body, meta))

def build(start, kind, idx, fm, host, wr, place, ctx, lit=None):
    sset, _ = STARTS[start]
    T = target(kind, idx, lit)
    tw = form(fm, T)
    W = WRITES[wr] if wr else None
    pre, post, words, tail = '', '', [tw], ''
    if W:
        if place == 'early':   words = [W, tw]
        elif place == 'late':  words = [tw, W]
        elif place == 'same_pre':
            # write substitution inside the same word, before the read (only meaningful for bare/suffix/prefix)
            words = [W + tw]
        elif place == 'same_post': words = [tw + W]
        elif place == 'pre_stmt':
            pre = W[1:-1] + '\n'
        elif place == 'post_stmt':
            tail = '\n' + W[1:-1]
        elif place == 'mid3':   words = ['k', W, tw]
        elif place == 'late2':  words = ['k', tw, W]
        elif place == 'braced_w': words = ['{' + W + '}', tw]   # write is a braced word: no write
        elif place == 'quoted_w': words = ['"' + W + '"', tw]   # quoted write, still substituted
    if HOSTS[host][1] is False and place in ('early', 'late', 'mid3', 'late2', 'braced_w', 'quoted_w'):
        return None
    if host in ('slen', 'foreach', 'set') and len(words) != 1 and place in ('same_pre','same_post'):
        words = words  # single word anyway
    body = SETUP_LS + sset + '\n' + pre + stmt(host, words) + tail
    meta = dict(start=start, kind=kind, idx=idx, form=fm, host=host, write=wr, place=place, ctx=ctx, lit=lit)
    return wrap(ctx, body), meta

# ---- systematic core: every word form x host list/lappend/set x 4 write placements x 3 starts (lindex $i)
n = 0
core = []
for fm in ['bare','braced','quoted','quotedp','suffix','prefix','nest1','nest2','expand','expandb','escaped','escquote','bracequote','lbrace','exprw']:
    for start in ['c5','loop5','c1']:
        for host in ['list','puts','set']:
            for wr, place in [(None,None),('set0','early'),('set0','late'),('set5','early'),('set0','pre_stmt'),('set5','pre_stmt'),('set0','same_pre'),('set0','post_stmt'),('incrm4','early')]:
                core.append(dict(start=start, kind='lindex', idx='$i', fm=fm, host=host, wr=wr, place=place, ctx='top'))
rnd.shuffle(core)
core = core[:260]
# ---- writes catalogue: every write form, early and late, bare/braced, lindex, 3 starts
cat = []
for wr in WRITES:
    for place in ['early','late']:
        for start in ['c5','c1','c0','loop5']:
            for fm in ['bare','braced']:
                cat.append(dict(start=start, kind='lindex', idx='$i', fm=fm, host='lappend', wr=wr, place=place, ctx='top'))
rnd.shuffle(cat); cat = cat[:170]
# ---- other kinds / hosts / ctx / index forms
oth = []
for _ in range(200):
    oth.append(dict(start=rnd.choice(list(STARTS)), kind=rnd.choice(['lindex','sindex']), idx=rnd.choice(list(IDX)),
        fm=rnd.choice(['bare','braced','quoted','quotedp','suffix','nest1','expand','escaped']),
        host=rnd.choice(list(HOSTS)), wr=rnd.choice([None]+list(WRITES)),
        place=rnd.choice(['early','late','mid3','late2','pre_stmt','post_stmt','same_pre','same_post','braced_w','quoted_w']),
        ctx=rnd.choice(['top','proc','if','while','foreachc','dead','catch'])))
lits = []
for lit in ['{a b c}', '"a b c"', '[list a b c]', '{a b c d e f}', '"a b c d e f"']:
    for start in ['c5','c1','loop5']:
        for fm in ['bare','braced','quoted','nest1']:
            for wr,place in [(None,None),('set0','early')]:
                lits.append(dict(start=start, kind='lindex', idx='$i', fm=fm, host='list', wr=wr, place=place, ctx='top', lit=lit))
specs = core + cat + oth + lits
seen = set()
for sp in specs:
    r = build(sp['start'], sp['kind'], sp['idx'], sp['fm'], sp['host'], sp['wr'], sp['place'], sp['ctx'], sp.get('lit'))
    if r is None: continue
    body, meta = r
    if body in seen: continue
    seen.add(body)
    add(f'f{len(fixtures):04d}', body, meta)

# ---- hand-written extras: lset / lrange / expr / if-while-for bodies / expansion / misc
extra = {}
H = 'set l {a b c}\nset s abc\nset out {}\n'
L5 = 'for {set i 0} {$i < 5} {incr i} {}\n'
extra['lset_direct5']   = H + 'set i 5\nlset l $i x\n'
extra['lset_direct3']   = H + 'set i 3\nlset l $i x\n'
extra['lset_direct1']   = H + 'set i 1\nlset l $i x\n'
extra['lset_loop5']     = H + L5 + 'lset l $i x\n'
extra['lset_subword']   = H + 'set i 5\nlist [lset l $i x]\n'
extra['lset_braced']    = H + 'set i 5\nlist {[lset l $i x]}\n'
extra['lset_early']     = H + 'set i 5\nlist [set i 0] [lset l $i x]\n'
extra['lset_prewrite']  = H + 'set i 0\nlist [set i 5] [lset l $i x]\n'
extra['lrange_5']       = H + 'set i 5\nlrange $l $i end\n'
extra['lrange_sub']     = H + 'set i 5\nlist [lrange $l $i end]\n'
extra['lrange_braced']  = H + 'set i 5\nlist {[lrange $l $i end]}\n'
extra['expr_read5']     = H + 'set i 5\nexpr {[lindex $l $i] eq ""}\n'
extra['expr_write_first'] = H + 'set i 5\nexpr {[set i 0] + [string length [lindex $l $i]]}\n'
extra['expr_write_after'] = H + 'set i 0\nexpr {[string length [lindex $l $i]] + [set i 5]}\n'
extra['expr_braced_cmd'] = H + 'set i 5\nset r [expr {"[lindex $l $i]" eq ""}]\n'
extra['if_cond']        = H + 'set i 5\nif {[lindex $l $i] eq ""} {set r 1}\n'
extra['while_cond']     = H + 'set i 5\nset n 0\nwhile {[lindex $l $i] eq "" && $n < 1} {incr n}\n'
extra['if_body_braced'] = H + 'set i 5\nif {1} {puts {[lindex $l $i]}}\n'
extra['if_body_whole']  = H + 'set i 5\nif {1} {puts [lindex $l $i]}\n'
extra['while_body_braced'] = H + 'set i 5\nset n 0\nwhile {$n < 1} {incr n; list {[lindex $l $i]}}\n'
extra['for_body_i']     = H + 'for {set i 0} {$i < 5} {incr i} {list [lindex $l $i]}\n'
extra['for_body_after'] = H + 'for {set i 0} {$i < 5} {incr i} {}\nlist [lindex $l $i]\n'
extra['for_bodyset']    = H + 'for {set i 0} {$i < 5} {incr i} {list [set i 0]}\nlist [lindex $l $i]\n'
extra['foreach_listword'] = H + 'set i 5\nforeach x [lindex $l $i] {list $x}\n'
extra['foreach_listword_braced'] = H + 'set i 5\nforeach x {[lindex $l $i]} {list $x}\n'
extra['foreach_listword_early'] = H + 'set i 5\nforeach x [set i 0] [lindex $l $i] {list $x}\n'
extra['foreach_var_write'] = H + 'set i 5\nforeach i {0} {}\nlist [lindex $l $i]\n'
extra['foreach_var_inbody'] = H + 'set i 5\nforeach i {0 1} {list [lindex $l $i]}\n'
extra['foreach_var_after_early'] = H + 'set i 5\nlist [foreach i {0} {}] [lindex $l $i]\n'
extra['lassign_early']  = H + 'set i 5\nlist [lassign {0} i] [lindex $l $i]\n'
extra['lassign_stmt']   = H + 'set i 5\nlassign {0} i\nlist [lindex $l $i]\n'
extra['scan_early']     = H + 'set i 5\nlist [scan 0 %d i] [lindex $l $i]\n'
extra['scan_late']      = H + 'set i 5\nlist [lindex $l $i] [scan 0 %d i]\n'
extra['incr_early']     = H + 'set i 5\nlist [incr i -5] [lindex $l $i]\n'
extra['incr_late']      = H + 'set i 5\nlist [lindex $l $i] [incr i -5]\n'
extra['append_early']   = H + 'set i 5\nlist [append i 0] [lindex $l $i]\n'
extra['lappend_early']  = H + 'set i 5\nlist [lappend l d e f] [lindex $l $i]\n'
extra['lappend_iinlist']= H + 'set i 5\nlist [lappend i 0] [lindex $l $i]\n'
extra['write_in_braced_other'] = H + 'set i 5\nlist {[set i 0]} [lindex $l $i]\n'
extra['write_in_quoted_other'] = H + 'set i 5\nlist "[set i 0]" [lindex $l $i]\n'
extra['write_in_expandw'] = H + 'set i 5\nlist {*}[set i 0] [lindex $l $i]\n'
extra['write_in_nested_early'] = H + 'set i 5\nlist [list [set i 0]] [lindex $l $i]\n'
extra['write_in_nested_inread'] = H + 'set i 5\nlist [lindex $l [set i 0]]\n'
extra['write_in_ifcmd']   = H + 'set i 5\nlist [if {1} {set i 0}] [lindex $l $i]\n'
extra['write_in_proc']    = H + 'proc w {} {upvar i i; set i 0}\nset i 5\nlist [w] [lindex $l $i]\n'
extra['write_in_proc_late']= H + 'proc w {} {upvar i i; set i 0}\nset i 5\nlist [lindex $l $i] [w]\n'
extra['write_catch_early']= H + 'set i 5\nlist [catch {set i 0}] [lindex $l $i]\n'
extra['write_uplevel_early']= H + 'set i 5\nlist [uplevel 0 {set i 0}] [lindex $l $i]\n'
extra['write_eval_early'] = H + 'set i 5\nlist [eval {set i 0}] [lindex $l $i]\n'
extra['write_subst_early']= H + 'set i 5\nlist [subst {[set i 0]}] [lindex $l $i]\n'
extra['write_unset_early']= H + 'set i 5\nlist [unset i] [lindex $l $i]\n'
extra['proc_arg_i']     = H + 'proc q {i} {global l; list [lindex $l $i]}\nq 5\n'
extra['proc_arg_braced']= H + 'proc q {i} {global l; list {[lindex $l $i]}}\nq 5\n'
extra['proc_arg_early'] = H + 'proc q {i} {global l; list [set i 0] [lindex $l $i]}\nq 5\n'
extra['proc_arg_late']  = H + 'proc q {i} {global l; list [lindex $l $i] [set i 0]}\nq 5\n'
extra['proc_local_l']   = 'proc q {} {set l {a b c}; set i 5; list [set i 0] [lindex $l $i]}\nq\n'
extra['proc_local_l_ctl'] = 'proc q {} {set l {a b c}; set i 5; list [lindex $l $i]}\nq\n'
extra['proc_local_l_late'] = 'proc q {} {set l {a b c}; set i 5; list [lindex $l $i] [set i 0]}\nq\n'
extra['proc_local_l_braced'] = 'proc q {} {set l {a b c}; set i 5; list {[lindex $l $i]}}\nq\n'
extra['expand_whole']   = H + 'set i 5\nlist {*}[lindex $l $i]\n'
extra['expand_list_arg']= H + 'set i 5\nlist [lindex {*}$l $i]\n'
extra['expand_idx_args']= H + 'set a {a b}\nset i 5\nlist [lindex $l {*}$a]\n'
extra['expand_early']   = H + 'set i 5\nlist {*}[list [set i 0]] [lindex $l $i]\n'
extra['sindex_whole']   = H + 'set i 5\nlist [string index $s $i]\n'
extra['sindex_braced']  = H + 'set i 5\nlist {[string index $s $i]}\n'
extra['sindex_early']   = H + 'set i 5\nlist [set i 0] [string index $s $i]\n'
extra['sindex_late']    = H + 'set i 5\nlist [string index $s $i] [set i 0]\n'
extra['sindex_loop']    = H + L5 + 'list [string index $s $i]\n'
extra['sindex_loop_braced'] = H + L5 + 'list {[string index $s $i]}\n'
extra['sindex_stmt']    = H + 'set i 5\nstring index $s $i\n'
extra['sindex_stmt_loop'] = H + L5 + 'string index $s $i\n'
extra['lindex_stmt']    = H + 'set i 5\nlindex $l $i\n'
extra['lindex_stmt_loop'] = H + L5 + 'lindex $l $i\n'
extra['lindex_nested_2'] = H + 'set i 5\nlist [lindex [lindex $l 0] $i]\n'
extra['lindex_nested_list']= 'set l {{a b c}}\nset i 5\nlist [lindex [lindex $l 0] $i]\n'
extra['lindex_nested_list_early']= 'set l {{a b c}}\nset i 5\nlist [set i 0] [lindex [lindex $l 0] $i]\n'
extra['lindex_two_cands']= H + 'set i 5\nset j 5\nlist [lindex $l $i] [lindex $l $j]\n'
extra['lindex_two_cands_w']= H + 'set i 5\nset j 5\nlist [set j 0] [lindex $l $i] [lindex $l $j]\n'
extra['lindex_two_cands_w2']= H + 'set i 5\nset j 5\nlist [set i 0] [lindex $l $i] [lindex $l $j]\n'
extra['same_var_twice']  = H + 'set i 5\nlist [lindex $l $i] [set i 0] [lindex $l $i]\n'
extra['tab_sep']        = H + 'set i 5\nlist\t[set i 0]\t[lindex $l $i]\n'
extra['newline_cont']   = H + 'set i 5\nlist [set i 0] \\\n  [lindex $l $i]\n'
extra['semi_cmds']      = H + 'set i 5; list [set i 0] [lindex $l $i]; list {[lindex $l $i]}\n'
extra['crlf']           = (H + 'set i 5\nlist [set i 0] [lindex $l $i]\n').replace('\n', '\r\n')
extra['comment_braced'] = H + 'set i 5\n# list {[lindex $l $i]}\nlist 1\n'
extra['dict_for_body']  = H + 'set i 5\ndict for {k v} {a 1} {list [lindex $l $i]}\n'
extra['dict_for_braced']= H + 'set i 5\ndict for {k v} {a 1} {list {[lindex $l $i]}}\n'
extra['switch_body']    = H + 'set i 5\nswitch x {x {list [lindex $l $i]}}\n'
extra['switch_body_braced'] = H + 'set i 5\nswitch x {x {list {[lindex $l $i]}}}\n'
extra['switch_early']   = H + 'set i 5\nswitch -- [set i 0] {0 {list [lindex $l $i]}}\n'
extra['catch_body']     = H + 'set i 5\ncatch {list [lindex $l $i]}\n'
extra['catch_early']    = H + 'set i 5\ncatch {list [set i 0] [lindex $l $i]}\n'
extra['catch_resvar']   = H + 'set i 5\ncatch {set i 0} i\nlist [lindex $l $i]\n'
extra['catch_resvar_early'] = H + 'set i 5\nlist [catch {set z 0} i] [lindex $l $i]\n'
extra['regexp_var_early']= H + 'set i 5\nlist [regexp {(0)} 0 -> i] [lindex $l $i]\n'
extra['string_map_ctl'] = H + 'set i 5\nlist [string map {a b} [lindex $l $i]]\n'
extra['set_assign_early'] = H + 'set i 5\nset x [lindex $l $i]\nset i 0\n'
extra['set_assign_braced'] = H + 'set i 5\nset x {[lindex $l $i]}\n'
extra['set_assign_quoted'] = H + 'set i 5\nset x "[lindex $l $i]"\n'
extra['array_elem']     = H + 'set a(1) 5\nlist [lindex $l $a(1)]\n'
extra['ns_proc']        = 'namespace eval n {proc q {} {set l {a b c}; set i 5; list {[lindex $l $i]} [lindex $l $i]}}\nn::q\n'
extra['ret_whole']      = H + 'proc q {l} {set i 5; return [lindex $l $i]}\nq {a b c}\n'
extra['ret_braced']     = H + 'proc q {l} {set i 5; return {[lindex $l $i]}}\nq {a b c}\n'
extra['ret_early']      = H + 'proc q {l} {set i 5; return [set i 0][lindex $l $i]}\nq {a b c}\n'
extra['two_stmt_braced_whole'] = H + 'set i 5\nlist {[lindex $l $i]}\nlist [lindex $l $i]\n'
extra['upvar_alias']    = H + 'set i 5\nupvar 0 i j\nlist [set j 0] [lindex $l $i]\n'
extra['i_array_write']  = H + 'set i 5\nset a(0) 0\nlist [array set a {0 0}] [lindex $l $i]\n'
extra['i_lappend_late'] = H + 'set i 5\nlist [lindex $l $i] [lappend i 0]\n'
for k, v in extra.items():
    add('x_' + k, v, dict(extra=True))

for name, body, meta in fixtures:
    with open(f'{OUT}/{name}.tcl', 'w', newline='') as f:
        f.write(body if body.endswith('\n') else body + '\n')
json.dump({n: m for n, b, m in fixtures}, open(f'{D}/fixtures/p2_meta.json', 'w'), indent=0)
print(len(fixtures), 'fixtures')
