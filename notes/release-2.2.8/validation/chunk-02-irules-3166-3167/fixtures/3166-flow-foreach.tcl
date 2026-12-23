when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    foreach e $v {log local0. $e}
}
