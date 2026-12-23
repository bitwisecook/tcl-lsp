when CLIENT_ACCEPTED {
    set v 1
}
when HTTP_REQUEST {
    switch -- [string tolower $v] {a {log local0. o}}
}
