proc p {} { set n 1; foreach a [incr n] b [incr n] {}; puts $n }
p
