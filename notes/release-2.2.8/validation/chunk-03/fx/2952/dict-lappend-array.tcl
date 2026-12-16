proc p {name k} { set a(k) {z {q}}; dict lappend ${name}($k) z r; return $a(k) }
foreach args {{a k} {b k}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
