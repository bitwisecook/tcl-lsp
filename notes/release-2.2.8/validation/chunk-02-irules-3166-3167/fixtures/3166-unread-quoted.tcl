when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    set v 1
    if {"[string trim $v]" eq "1"} {log local0. o}
}
