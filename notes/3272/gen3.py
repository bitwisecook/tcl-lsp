"""#3381's forms."""
import os
F=['if {[catch {set $n} v]} {puts none} else {puts $v}','puts [catch {set $n} v]$v','set r [catch {set $n} v]; puts $r$v','if {[catch {puts [set $n]}]} {puts none}',
'if {[catch {incr $n} v]} {puts none} else {puts $v}','puts [catch {lindex [set $n] 0} v]$v','puts [catch {expr {[set $n]+1}} v]$v','puts [catch {unset $n}]','catch {unset $n} m; puts $m','puts [unset $n]',
'puts [eval {set $n}]','puts [if {1} {set $n}]','puts [foreach q 1 {puts [set $n]}]','puts [lmap q 1 {set $n}]','time {puts [set $n]} 1; puts [string is digit [time {puts [set $n]} 1]]','puts [try {set $n} finally {}]','puts "{[incr $n]}"','puts "{[set $n]}"',
'while {[catch {set $n} v]} {break}; puts $v','return [catch {set $n} v]$v','return [if 1 {set $n}]','switch [if 1 {set $n}] {5 {puts five}}','for {set q 0} {$q < [if 1 {set $n}]} {incr q 9} {puts q}','puts [catch {puts "{[set $n]}"}]']
os.makedirs('p3',exist_ok=True)
for k,f in enumerate(F):
    f=f.replace('[time {puts [set $n]} 1]x','[string length [time {puts [set $n]} 1]]') if 0 else f
    for t,b in {'a':'set i 7; puts $i','b':'puts [info exists i]','c':''}.items():
        open(f'p3/f{k:02}_{t}.tcl','w').write(f'proc p n {{\nset i 5\n{f}\n{b}\n}}\nputs [catch {{p i}} e]\nputs $e\n')
        open(f'p3/f{k:02}_{t}t.tcl','w').write(f'set n i\nset i 5\n{f}\n{b}\n')
