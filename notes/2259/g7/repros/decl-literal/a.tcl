namespace eval mypkg {
    variable version 1
}
proc p {v} {
    namespace upvar ::mypkg version local
    return $local
}
puts [p x]
