namespace eval mypkg {
    variable version 1
}
proc p {v} {
    namespace upvar ::mypkg $v local
    return $local
}
puts [p version]
