proc p {} { return 1 }
when HTTP_REQUEST {
    call p
}
