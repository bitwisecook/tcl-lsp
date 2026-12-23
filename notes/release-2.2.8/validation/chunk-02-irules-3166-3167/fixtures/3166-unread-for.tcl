when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    set v 1
    for {} {$v<3} {incr v} {log local0. o}
}
