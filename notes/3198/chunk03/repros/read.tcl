proc t {} {tailcall uplevel 1 {puts $n}}
proc q {} {t}
proc r {} {set n 5; q; set n 2; return $n}
puts [r]
