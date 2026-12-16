proc q {name} { upvar 0 $name v; incr v }
proc p {} { set n 40; set n 2; return $n }
set z 1; q z
puts [list [p] $z]
