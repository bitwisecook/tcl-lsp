
proc p {} {set n 9223372036854775807; set c incr; set d 1; $c n $d; puts $n}
puts [catch p r]:$r
proc q {} {set n -9223372036854775808; set c incr; set d 1; $c n $d; puts $n}
puts [catch q r]:$r
proc s {} {set n 2147483647; set c incr; set d 1; $c n $d; puts $n}
puts [catch s r]:$r
