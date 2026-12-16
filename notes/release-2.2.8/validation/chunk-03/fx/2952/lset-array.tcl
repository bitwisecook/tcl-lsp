proc p {name k} { set a(k) {a b c}; lset ${name}($k) 1 Z; return $a(k) }
foreach args {{a k} {b k}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
