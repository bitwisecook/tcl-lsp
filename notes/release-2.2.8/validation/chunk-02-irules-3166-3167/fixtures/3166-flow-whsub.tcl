when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    while {[string length $v]<3} {append v x}
}
