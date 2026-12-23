when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    if {"[string trim $v]" eq "1"} {log local0. o}
}
