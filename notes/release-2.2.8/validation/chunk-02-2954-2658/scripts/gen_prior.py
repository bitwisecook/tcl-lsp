#!/usr/bin/env python3
"""Second family: variables written by an EARLIER statement, then by-name operands / index substitutions in eager hosts.
Any W210 here is a false positive unless tclsh fails. Output fx2/NNN.tcl (all proc-wrapped)."""
from pathlib import Path
root = Path(__file__).resolve().parent.parent
out = root / 'fx2'; out.mkdir(exist_ok=True)
pre = 'set k 1\nset v x\nset l {}\nset d {}\nset a(1) 0\nset b 5\nset n 3\n'
cmds = ['set a($k) 1', 'set a($k)', 'incr a($k)', 'incr b', 'incr n 2', 'append v $k', 'append a($k) x', 'lappend l $v', 'lappend a($k) $v',
 'dict set d $k $v', 'dict set d k v', 'dict incr d $k', 'array set a [list $k $v]', 'lassign [list $k $v] p q', 'gets stdin $v', 'gets stdin buf',
 'regexp {x} $v m', 'regsub x $v y r', 'scan $n %d z', 'unset a($k)', 'unset -nocomplain a($k)', 'info exists a($k)', 'lindex $l $k', 'lset l 0 $v',
 'string length $v', 'expr {$k + $n}', 'set $v 1', 'set ${v}2 1', 'upvar 0 b alias', 'array exists a', 'array size a', 'array get a', 'dict get $d $k', 'dict exists $d $k',
 'string index $v $k', 'llength $l', 'format %s $v', 'join [list $k $v] ,', 'catch {incr b} m', 'set a(x$k) $v', 'set a($k$k) 1', 'set a([incr n]) 1', 'set a([set k]) 1',
 'array set a [list [set k] 1]', 'incr a([set k])', 'lappend a($v) $k', 'append ::g($k) x', 'set ::g($k) 1', 'incr ::cnt($k)', 'namespace eval ns {set a(1) 1}', 'dict with d {}', 'info exists k', 'info exists $v']
hosts = [('puts', 'puts [@@]'), ('list', 'puts [list [@@] $k]'), ('dq', 'puts "[@@] $v"'), ('lappend', 'lappend res [@@]'),
         ('set', 'set r [@@]'), ('return', 'return [@@]'), ('expr', 'expr {[@@] + 0}'), ('if', 'if {[@@]} {}'), ('foreach', 'foreach x [@@] {}')]
names = []; i = 0
for ci, c in enumerate(cmds):
    for hn, h in hosts:
        i += 1
        body = pre + h.replace('@@', c)
        n = f'{i:04d}-c{ci:02d}-{hn}'
        (out / f'{n}.tcl').write_text('proc p {} {\n' + body + '\n}\np\n')
        names.append(n)
(root / 'manifest2.txt').write_text('\n'.join(names) + '\n'); print(len(names))
