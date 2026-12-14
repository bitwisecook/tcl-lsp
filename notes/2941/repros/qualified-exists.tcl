namespace eval ns {set a(x) 1}
proc p {k} {
    puts [info exists ::ns::a($k)]
}
p x
