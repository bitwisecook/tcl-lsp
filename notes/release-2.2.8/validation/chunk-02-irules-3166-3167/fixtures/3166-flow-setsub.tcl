when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    set w [string length $v]; log local0. $w
}
