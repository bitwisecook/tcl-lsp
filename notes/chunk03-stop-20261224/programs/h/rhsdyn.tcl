proc p {c} {set v c; set x $c; if {$c} {puts [set $v 9]; puts "x=$x"}}
p 1
p 0
p 3
