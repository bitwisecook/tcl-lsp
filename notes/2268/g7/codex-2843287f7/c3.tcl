proc p {} { set a(x) 1; puts [info exists {a($k)}] }
p
