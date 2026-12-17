proc p {} {
proc _clr {n e o} {upvar 1 $n v; unset v}
trace add variable x write _clr
puts [list [set x 7] $x]
}
p
