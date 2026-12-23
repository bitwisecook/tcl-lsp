when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    if {[class match $v equals dg]} {log local0. o}
}
