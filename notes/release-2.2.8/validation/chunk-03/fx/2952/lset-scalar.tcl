proc p {name} { set l {a b c}; lset $name 1 Z; return $l }
foreach args {{l} {m}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
