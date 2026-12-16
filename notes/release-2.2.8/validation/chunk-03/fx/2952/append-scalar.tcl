proc p {name} { set s x; append $name y; return $s }
foreach args {{s} {t}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
