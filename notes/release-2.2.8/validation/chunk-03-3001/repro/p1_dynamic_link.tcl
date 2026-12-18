proc linkg {} {uplevel 1 {global n}}
proc ginc {} {global n; incr n}
set ::n 0
proc q {} {set c linkg; $c; set n 1; ginc; return $n}
puts [q]
