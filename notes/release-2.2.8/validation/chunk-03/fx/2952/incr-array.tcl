proc p {name k} { set a(k) 40; set a(j) 1; incr ${name}($k); return [list $a(k) $a(j)] }
foreach args {{a k} {a j} {b k}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
