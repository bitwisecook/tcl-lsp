# A list keeps its elements after a command reads it as a string (#3823).
set l [split a,b,c ,]; string length $l; puts $l
lindex $l 1; puts $l
string index $l 1; puts $l; lappend l d; puts $l
set m [list 1.0 { a b } [expr {1+1}]]; string length $m; lappend m x; puts $m; puts [lindex $m 1]
set n "a  b   {c}"; llength $n; string length $n; lindex $n 0; puts "<$n>"; lappend n e; puts "<$n>"
set p {a b}; llength $p; string length $p; puts $p
set k "x 1 y 2 x 3"; lindex $k 1; string length $k; puts [lindex $k 3]; puts [llength $k]
set w [list 0x10 010 { 5 }]; incr x [lindex $w 0]; string length $w; puts [lindex $w 0],$x,$w
proc s l {string length $l; lset l 1 Q; return $l}; set a [split 1,2,3 ,]; puts [s $a]$a
set u [list a b]; append u " c"; puts [llength $u]; set u2 [lreplace $u 0 0]; string length $u2; puts [lreverse $u2],[lsort $u2],[join $u2 -]
