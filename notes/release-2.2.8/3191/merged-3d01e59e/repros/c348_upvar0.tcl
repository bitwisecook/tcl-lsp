proc ginc {} {global n; incr n}
set ::n 0
proc t {} {tailcall upvar #0 n n}
proc q {} {t; set n 1; ginc; return $n}
puts [q]
