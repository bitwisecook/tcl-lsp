set c catch
$c {set a 1; set x [list "oops]} m o
puts [dict get $o -errorinfo]
puts ---
$c {set arr(k) 1; set y $arr([list "oops])} m o
puts [dict get $o -errorinfo]
puts ---
$c {set z [list [string length "q]]} m o
puts [dict get $o -errorinfo]
