puts "FXMARK 52_3001_fixtures_c41-incr"
proc p {} { set n 1; foreach v [incr n] {}; puts $n }
p
