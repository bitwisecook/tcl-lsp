when HTTP_REQUEST {
    if {![info exists n]} { set n 0 }
    incr n
    log local0. $n
}
