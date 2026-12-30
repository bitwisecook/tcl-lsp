namespace eval q {variable n; proc inc {} {variable n; incr n}; proc r {} {variable n; set n 0; while {$n < 3} {inc}; puts $n}}
q::r
