when CLIENT_ACCEPTED {
    set mode 1
}
when HTTP_REQUEST {
    upvar 0 mode m
    log local0. $m
}
