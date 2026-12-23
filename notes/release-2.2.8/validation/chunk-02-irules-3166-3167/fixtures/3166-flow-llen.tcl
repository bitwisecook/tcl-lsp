when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    if {[llength $v]} {log local0. o}
}
