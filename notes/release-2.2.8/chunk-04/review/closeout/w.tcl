proc f {} {set n 0; foreachLine l t.txt {incr n; puts $l}; return $n}
puts [f]
