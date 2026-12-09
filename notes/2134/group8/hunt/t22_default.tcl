proc p {a} {if {$a} {return 1}; return 2}
proc q {{x [p maybe]}} {return $x}
puts [catch {q} m]; puts $m
puts [p 0]
