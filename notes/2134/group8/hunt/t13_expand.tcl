proc p {a} {if {$a} {return 1}; return 2}
set l {p maybe}; puts [catch {{*}$l} m]; puts $m
puts [p 0]
