proc p {name} { set a(k) 40; set a(j) 2; incr ${name}(j); return [array get a] }
foreach args {{a} {b}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
