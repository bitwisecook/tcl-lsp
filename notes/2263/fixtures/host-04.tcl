proc p {} {set x 1; foreach i [unset x] {}; puts $x}
p
