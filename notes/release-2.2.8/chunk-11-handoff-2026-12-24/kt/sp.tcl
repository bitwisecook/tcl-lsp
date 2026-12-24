proc bump {} {upvar 1 n n; incr n 4}
proc p {} {set n 5; set r [expr "$n + [incr n]"]; append r [expr "$n*2"]; puts $n; set n 8; return $r,$n}
puts [p]
