when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    while {1} {log local0. $v; incr v; break}
}
