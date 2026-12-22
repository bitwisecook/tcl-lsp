namespace eval k {proc p {} {set d 1; set n 9223372036854775807; incr n $d; return $n}}
puts [catch k::p r]:$r
