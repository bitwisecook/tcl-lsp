namespace eval ns {interp alias {} ::ns::plus {} incr n}
proc ns::p {x} {set n 41; set y [plus]; if {[plus 2]>0} {puts $n$y}}
proc p {x} {ns::p $x}
p 0
p 1
