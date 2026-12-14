proc p {} { set a(x) 5; set i x; set a($i) }
puts [p]
