proc p {c} { set x [expr {$c*2}]; if {$c} { catch {set z 1}; puts "x=$x z=$z" } else { puts none } }
foreach args {{0} {1}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
