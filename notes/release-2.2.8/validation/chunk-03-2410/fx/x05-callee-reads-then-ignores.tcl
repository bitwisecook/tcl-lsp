proc peek {n} {upvar 1 $n v; set copy $v; return $copy}
set g 1
peek g
puts $g
