when CLIENT_ACCEPTED {
    set v(a) 1
}
when HTTP_REQUEST {
    set v(a) 1
    if {$v(a)} {log local0. o}
}
