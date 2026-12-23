proc p {} { return 1 }
when HTTP_REQUEST {
    switch -- [HTTP::uri] {a {call p}}
}
