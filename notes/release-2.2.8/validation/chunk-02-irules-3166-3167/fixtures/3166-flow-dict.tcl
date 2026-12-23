when CLIENT_ACCEPTED {
    set v [dict create k 1]
}
when HTTP_REQUEST {
    if {[dict exists $v k]} {log local0. o}
}
