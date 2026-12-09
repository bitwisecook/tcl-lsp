proc p {a} {if {$a} {return 1}; return 2}
set cmd p; puts [catch {$cmd maybe} m]; puts $m
puts [p 0]
