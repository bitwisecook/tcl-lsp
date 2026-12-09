proc p {a} {if {$a} {return 1}; return 2}
puts [catch {if {1} {puts [p maybe]}} m]; puts $m
puts [p 0]
