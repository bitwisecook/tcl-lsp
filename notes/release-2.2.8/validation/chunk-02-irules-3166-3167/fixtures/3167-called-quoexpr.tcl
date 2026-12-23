proc p {} { return 1 }
when HTTP_REQUEST {
    if {"[call p]" eq "1"} {log local0. o}
}
