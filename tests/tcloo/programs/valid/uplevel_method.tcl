oo::class create C {method with {vn body} {upvar 1 $vn v; set v 5; uplevel 1 $body}}
proc t {} {[C new] with q {incr q}; return $q}
puts [t]
