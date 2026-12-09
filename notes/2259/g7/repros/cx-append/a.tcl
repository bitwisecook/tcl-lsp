namespace eval ::ns { variable v 1 }
proc p {} { set n ::ns::; append n v; set $n 2 }
p
