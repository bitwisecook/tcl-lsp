proc p {} { return 1 }
when HTTP_REQUEST {
    set a(0) x
    log local0. $a([call p])
}
