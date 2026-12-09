proc p {k} { set a(x) 1; if {[info exists a([lindex x 0])]} {puts yes} }
puts [p x]
