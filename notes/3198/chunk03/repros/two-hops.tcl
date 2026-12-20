proc t {} {tailcall uplevel 2 {set n 7}}
proc q {} {t}
proc r {} {q}
proc s {} {set n 1; r; return $n}
puts [s]
