set ::g 40
proc p {name} { set ::g 40; incr $name; return $::g }
foreach args {{::g} {g} {::h}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
