proc p {c} { set x [expr {$c*2}]; if {$c} { catch {set x 77}; puts "x=$x" } else { puts none } }
foreach args {{0} {1}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
