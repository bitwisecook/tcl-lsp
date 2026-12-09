proc p {k} { set a(x) 1; foreach v [info exists a($k)] {puts $v} }
p x
