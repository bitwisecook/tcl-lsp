oo::class create C {method l {} {uplevel 1 {global n}}}
C create o
proc ginc {} {global n; incr n}
set ::n 0
proc q {} {o l; set n 1; ginc; return $n}
puts [q]
