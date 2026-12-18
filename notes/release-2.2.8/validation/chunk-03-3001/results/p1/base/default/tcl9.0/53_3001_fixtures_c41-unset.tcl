puts "FXMARK 53_3001_fixtures_c41-unset"
proc q {} { set x 1; foreach v [unset x] {}; puts [info exists x] }
q
