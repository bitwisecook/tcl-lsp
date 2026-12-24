when HTTP_REQUEST {
    if {[info exists last]} { log local0. $last }
}
when HTTP_RESPONSE {
    set last [HTTP::status]
}
