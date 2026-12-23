when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    set v 1
    if {1 && [string length $v]} {log local0. o}
}
