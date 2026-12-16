proc p {name k} { set a(k) {z 1}; dict incr ${name}($k) z; return $a(k) }
foreach args {{a k} {b k}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
