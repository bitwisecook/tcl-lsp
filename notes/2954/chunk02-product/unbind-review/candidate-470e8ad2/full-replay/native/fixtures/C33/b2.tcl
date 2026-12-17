proc p {} {set a(x) 1; if {[info exists {a($k)}]} {puts yes}}
p
