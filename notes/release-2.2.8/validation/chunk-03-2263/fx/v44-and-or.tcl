proc p {} { set x 1; if {1 && [unset x] eq ""} { }; puts $x }
p
