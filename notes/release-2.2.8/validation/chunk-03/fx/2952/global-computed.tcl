proc p {name} { global g; set g 40; incr $name; return $g }
foreach args {{g} {h}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
