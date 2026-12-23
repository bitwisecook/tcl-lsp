proc p {} { return 1 }
when HTTP_REQUEST {
    while {[call p]} {break}
}
