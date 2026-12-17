proc p {k} { set a(x) 1; if {[info exists a(${k})]} {puts yes} }
puts [p x]
