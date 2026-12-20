interp alias {} tc {} ::tailcall
proc t {} {uplevel 1 {return [::tc ::uplevel 1 {puts $n}]}}
proc q {} {t}
proc r {} {q}
proc s {} {set n 5; r; set n 2; return $n}
puts [s]
