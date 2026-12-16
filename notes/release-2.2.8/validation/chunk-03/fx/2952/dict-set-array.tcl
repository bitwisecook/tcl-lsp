proc p {name k} { set a(k) {z 1}; dict set ${name}($k) z 9; return $a(k) }
foreach args {{a k} {b k}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
