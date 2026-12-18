namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}
proc q {} {set ns::n 1; ns::inc; return $ns::n}
puts [q]
