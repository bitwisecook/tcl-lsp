proc p {a} {if {$a} {return 1}; return 2}
puts [catch {expr {[p maybe]+1}} m]; puts $m
puts [p 0]
