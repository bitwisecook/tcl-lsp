when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    set v 1
    switch -- $v {a {log local0. o}}
}
