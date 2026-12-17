proc setit {n val} {uplevel #0 [list set $n $val]}
proc c {} {setit ::g 5}
set g 1
c
puts $g
