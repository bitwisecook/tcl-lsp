proc p {a} {if {$a} {return 1}; return 2}
set s [string map {@ maybe} {p @}]; puts [catch {eval $s} m]; puts $m
puts [p 0]
