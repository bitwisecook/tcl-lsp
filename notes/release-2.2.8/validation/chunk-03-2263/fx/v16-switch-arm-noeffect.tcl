proc p {} { set x 1; set k a; switch $k { a { puts a } b { puts [unset x] } }; puts $x }
p
