proc p {a} {if {$a} {return 1}; return 2}
set c [list p maybe]; puts [catch {eval $c} m]; puts $m
puts [p 0]
