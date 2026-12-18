puts "FXMARK 01_2262__body-read"
proc p {} { set n 1; foreach v [list [incr n] [incr n]] { puts "$v $n" }; puts $n }
p
