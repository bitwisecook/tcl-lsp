when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    if {[string match "a*" $v]} {log local0. o}
}
