proc p {a} {set b [expr {$a>1}]; return [expr {$b+0}]}
puts [p 2]
