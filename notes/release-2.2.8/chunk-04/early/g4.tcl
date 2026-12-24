### ev1
proc p {} {set v 1; uplevel 0 {incr v}; puts $v; eval {set v 7}; puts $v; eval set v 8}
p
### ev2
proc p {} {set v 1; eval {set v 7}; puts $v; eval set v 8; puts $v}
p
### ev3
proc p {} {set v 1; uplevel 0 {incr v}; puts $v; eval {set v 7}; puts x}
p
### ev4
proc p {} {set v 1; puts $v; eval {set v 7}; puts x; eval [list set v 9]; puts $v}
p
### ev5
proc pq {} {eval {set v 7}; puts $v; eval [list set v 9]; puts $v}
pq
