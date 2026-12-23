when CLIENT_ACCEPTED {
    set v(a) 1
}
when HTTP_REQUEST {
    if {$v(a)} {log local0. o}
}
