proc w {} {upvar 2 n x; set x 7}
proc t {} {tailcall w}
proc q {} {t}
proc r {} {set n 1; set call [q]; set value $n; return $value}
puts [r]
