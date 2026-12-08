proc p {} { set missing }
puts [catch p m]
puts $m
