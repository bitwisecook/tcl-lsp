proc p {} { return 1 }
when HTTP_REQUEST {
    log local0. "a[call p]"
}
