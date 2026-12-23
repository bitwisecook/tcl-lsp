proc q {a} { return $a }
when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    if {[call q $v]} {log local0. o}
}
