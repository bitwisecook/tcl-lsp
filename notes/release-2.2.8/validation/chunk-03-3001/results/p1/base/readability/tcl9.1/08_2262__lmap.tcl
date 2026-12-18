puts "FXMARK 08_2262__lmap"
proc p {} { set n 1; lmap v [incr n] {}; puts $n }
p
