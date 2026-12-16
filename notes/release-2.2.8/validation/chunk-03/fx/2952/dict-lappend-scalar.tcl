proc p {name} { set d {k {a}}; dict lappend $name k b; return $d }
foreach args {{d} {e}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
