proc p {} { set a(x) 1; if {[info exists a(y)]} {puts yes} else {puts no} }
p
