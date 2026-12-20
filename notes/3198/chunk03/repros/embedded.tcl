proc t {} {return [tailcall uplevel 1 {set n 7}]}
proc q {} {t}
proc r {} {set n 1; q; return $n}
puts [r]
