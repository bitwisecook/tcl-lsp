namespace eval k {}; rename incr ::k::plus
proc p {} {set n 9223372036854775807; set d 1; k::plus n $d; puts $n}
puts [catch p r]:$r
proc q {} {set n -9223372036854775808; set d 1; k::plus n $d; puts $n}
puts [catch q r]:$r
proc s {} {set n 2147483647; set d 1; k::plus n $d; puts $n}
puts [catch s r]:$r
