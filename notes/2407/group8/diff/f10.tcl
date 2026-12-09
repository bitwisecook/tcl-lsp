proc a {} {set y 1; b y; return $y}
if {[info exists argv0]} {
    proc b {name} {upvar 1 $name v; incr v 10}
} else {
    proc b {name} {upvar 1 $name v; incr v 20}
}
puts [a]
