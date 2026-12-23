when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    foreach e {1 2} {log local0. $v; set v $e}
}
