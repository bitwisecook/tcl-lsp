proc p {name} { set a(k) 1; set a(k) 2; set c 0; return [list $a(k) $c] }
foreach args {{a} {b}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
