proc p {k} { set a(x) 1; set v $a($k); puts $v }
puts [p x]
