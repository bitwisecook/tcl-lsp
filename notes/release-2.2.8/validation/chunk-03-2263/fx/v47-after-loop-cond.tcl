proc p {} { set x 1; while {[unset x] eq ""} { break }; puts $x }
p
