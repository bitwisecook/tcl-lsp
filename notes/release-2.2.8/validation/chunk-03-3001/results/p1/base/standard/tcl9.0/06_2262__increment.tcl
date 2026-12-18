puts "FXMARK 06_2262__increment"
proc p {} { set n 1; foreach v [incr n] {}; puts $n }
p
