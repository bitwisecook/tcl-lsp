proc p {name} { set n 40; upvar 0 n alias; incr $name; return $n }
foreach args {{alias} {n} {zz}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
