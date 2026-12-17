proc ls {n} {upvar 1 $n v; lset v 1 Z}
proc c {} {ls ::g}
set g {a b c}
c
puts $g
