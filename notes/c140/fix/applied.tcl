set x {[set pwned 1]}
set s [eval {set r $x}]
puts "s=$s pwned=[info exists pwned]"

