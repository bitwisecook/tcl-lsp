when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    set v 1
    while {1} {log local0. $v; incr v; break}
}
