when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    if {[expr {$v?1:0}]} {log local0. o}
}
