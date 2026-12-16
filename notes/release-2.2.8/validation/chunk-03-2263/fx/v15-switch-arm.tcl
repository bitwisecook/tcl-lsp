proc p {} { set x 1; set k b; switch $k { a { puts a } b { puts [unset x] } }; puts $x }
p
