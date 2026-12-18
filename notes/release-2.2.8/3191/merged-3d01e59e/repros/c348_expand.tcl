proc ginc {} {global n; incr n}
set ::n 0
proc lk {} {uplevel 1 {global n}}
proc t {} {tailcall {*}[list lk]}
proc q {} {t; set n 1; ginc; return $n}
puts [q]
