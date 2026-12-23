when CLIENT_ACCEPTED {
    set v [dict create k 1]
}
when HTTP_REQUEST {
    set v 1
    if {[dict exists $v k]} {log local0. o}
}
