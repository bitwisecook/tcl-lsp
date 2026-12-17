proc two {a b} {upvar 1 $a x $b y; incr x; incr y}
proc c {} {two ::g ::g}
set g 1
c
puts $g
