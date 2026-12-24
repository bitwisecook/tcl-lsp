when CLIENT_ACCEPTED {
    set st(a) 1
    set st(b) 2
}
when HTTP_REQUEST {
    foreach k [array names st] { log local0. $k }
}
