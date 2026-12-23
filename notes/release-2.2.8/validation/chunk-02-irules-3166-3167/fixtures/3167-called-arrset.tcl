proc p {} { return 1 }
when HTTP_REQUEST {
    set a([call p]) 1; log local0. $a(1)
}
