when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    if {[HTTP::header value $v] ne ""} {log local0. o}
}
