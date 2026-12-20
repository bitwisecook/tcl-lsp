proc t {} {uplevel 1 {::tailcall ::uplevel 1 {set n 9}}}
proc q {} {t}
proc r {} {q}
proc s {} {set n 1; r; return $n}
puts [s]
