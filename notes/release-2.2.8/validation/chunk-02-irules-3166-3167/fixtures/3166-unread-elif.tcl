when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    set v 1
    if {[HTTP::uri] eq "/"} {log local0. a} elseif {[string length $v]} {log local0. o}
}
