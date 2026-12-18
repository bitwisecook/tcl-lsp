namespace eval ns {variable v 0}
proc ninc {} {incr ::ns::v}
proc t {} {tailcall namespace upvar ::ns v n}
proc q {} {t; set n 1; ninc; return $n}
puts [q]
