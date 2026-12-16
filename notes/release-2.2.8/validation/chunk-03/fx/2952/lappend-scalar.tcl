proc p {name} { set l {a}; lappend $name b; return $l }
foreach args {{l} {m}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
