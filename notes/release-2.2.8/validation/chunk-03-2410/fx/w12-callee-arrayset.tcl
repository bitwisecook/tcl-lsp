proc as {n} {upvar 1 $n v; array set v {k 9}}
proc c {} {as ::g}
array set g {k 1}
c
puts $g(k)
