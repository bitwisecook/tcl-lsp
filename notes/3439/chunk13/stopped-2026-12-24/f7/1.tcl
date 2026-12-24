namespace eval N {proc stop {} {return -code break}}
proc q {} {set n 0; foreach i {1 2 3} {set n $i; namespace eval N {stop}; set n 9}; puts $n}
q
