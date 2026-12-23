when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    if {[string length [string trim $v]]} {log local0. o}
}
