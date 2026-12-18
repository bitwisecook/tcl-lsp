proc ginc {} {global n; incr n}
set ::n 0
proc lk {} {uplevel 1 {global n}}
proc t {} {tailcall lk}
proc q {} {t; set n 1; ginc; set r $n; return $r}
puts [q]
