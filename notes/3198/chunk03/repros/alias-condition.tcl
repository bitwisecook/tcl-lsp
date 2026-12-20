proc t {} {tailcall upvar 1 n x}
proc q {} {t; incr x}
proc r {} {set n 1; if {[q] > 0} {}; return $n}
puts [r]
