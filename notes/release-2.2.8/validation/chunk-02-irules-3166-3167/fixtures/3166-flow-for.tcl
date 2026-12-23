when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    for {} {$v<3} {incr v} {log local0. o}
}
