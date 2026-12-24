proc p {} {set n 9223372036854775807; set l {n 1}; incr {*}$l; puts $n}
puts [catch p r]:$r
proc q {} {set n 9223372036854775807; set l {incr n 1}; {*}$l; puts $n}
puts [catch q r]:$r
