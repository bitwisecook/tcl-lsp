proc inc {} {global n; incr n}
proc r {} {global n; set n 0; while {$n < 3} {inc}; puts $n}
r
