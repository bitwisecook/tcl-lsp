when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    set v 1
    if {[HTTP::header value $v] ne ""} {log local0. o}
}
