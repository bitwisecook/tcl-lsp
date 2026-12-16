proc p {c} { set x [expr {$c*2}]; if {$c} { for {set x 7} {$x < 9} {incr x} { }; puts "x=$x" } else { puts none } }
foreach args {{0} {1}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
