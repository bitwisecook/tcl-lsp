namespace eval ns {set a(x) 1}
proc bump {k} {puts [incr ::ns::a($k)]}
bump x
