proc p {name k} { set a(k) x; append ${name}($k) y; return $a(k) }
foreach args {{a k} {a j} {b k}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
