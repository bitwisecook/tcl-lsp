proc p {a} {if {$a} {return 1}; return 2}
set i 0; while {$i<1} {puts "r=[p maybe]"; incr i}
puts [p 0]
