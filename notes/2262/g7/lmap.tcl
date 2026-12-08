proc p {} { set n 1; lmap v [incr n] {}; puts $n }
p
