proc q {} { set x 1; foreach v [unset x] {}; puts [info exists x] }
q
