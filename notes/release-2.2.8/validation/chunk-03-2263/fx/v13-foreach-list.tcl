proc p {} { set x 1; foreach i [list a [unset x] b] { puts $i }; puts $x }
p
