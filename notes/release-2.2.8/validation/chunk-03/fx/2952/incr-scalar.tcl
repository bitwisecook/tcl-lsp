proc p {name} { set n 40; incr $name; return $n }
foreach args {{n} {m}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
