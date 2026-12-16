proc p {c} {if {$c} {set x 1} else {set x 2}}
set f p
puts [$f 1]
puts [$f 0]
