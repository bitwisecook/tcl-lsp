
proc p {} {set n 9223372036854775807; set a(k) $n; set d 1; incr a(k) $d; set n $a(k); puts $n}
puts [catch p r]:$r
proc q {} {set n -9223372036854775808; set a(k) $n; set d 1; incr a(k) $d; set n $a(k); puts $n}
puts [catch q r]:$r
proc s {} {set n 2147483647; set a(k) $n; set d 1; incr a(k) $d; set n $a(k); puts $n}
puts [catch s r]:$r
