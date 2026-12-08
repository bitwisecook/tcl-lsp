puts [list ns-cmd [info commands ::tcl::array::*]]
array set x {a 1}
proc p {} { array set y {b 2}; array for {k v} y {puts "  proc body $k=$v"} }
puts [list proc [catch p r] $r]
