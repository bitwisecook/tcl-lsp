namespace eval mypkg {
    variable version 1
}
set ::other 0
proc p {} {
    set n other
    upvar #0 $n local
    set local 7
    return $local
}
puts [p]
