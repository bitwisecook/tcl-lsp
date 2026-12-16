proc p {} { set x 1; if {[unset x] eq ""} { puts "in" }; puts $x }
p
