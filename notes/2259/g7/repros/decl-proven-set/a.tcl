namespace eval mypkg {
    variable version 1
}
set ::other 0
proc p {} {
    set n other
    set $n 7
    return $::other
}
puts [p]
