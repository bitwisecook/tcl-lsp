proc q {} {return ok}
proc r {} {set n 1; q; return $n}
puts [r]
