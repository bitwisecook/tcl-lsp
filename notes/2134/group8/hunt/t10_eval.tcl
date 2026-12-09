proc p {a} {if {$a} {return 1}; return 2}
puts [catch {eval {puts "r=[p maybe]"}} m]; puts $m
puts [p 0]
