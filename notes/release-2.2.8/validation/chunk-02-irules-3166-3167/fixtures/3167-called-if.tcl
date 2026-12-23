proc p {} { return 1 }
when HTTP_REQUEST {
    if {[call p]} {log local0. o}
}
