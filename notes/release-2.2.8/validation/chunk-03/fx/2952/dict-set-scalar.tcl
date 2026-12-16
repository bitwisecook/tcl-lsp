proc p {name} { set d {k 1}; dict set $name k 2; return $d }
foreach args {{d} {e}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
