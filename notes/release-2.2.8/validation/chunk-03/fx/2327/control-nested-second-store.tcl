proc p {c d} { set v2 0; if {!$c} { puts a } else { set v2 2; if {$d} { incr v2; puts $v2 } } }
foreach args {{0 0} {0 1} {1 0} {1 1}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
