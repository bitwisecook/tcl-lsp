proc p {c} { set x [expr {$c*2}]; if {$c} { try { error boom } on error {} { set x 32 }; puts "x=$x" } else { puts none } }
foreach args {{0} {1}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
