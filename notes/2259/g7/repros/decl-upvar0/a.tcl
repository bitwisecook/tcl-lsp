namespace eval mypkg {
    variable version 1
}
proc p {v} {
    upvar #0 $v local
    return $local
}
puts [p ::mypkg::version]
