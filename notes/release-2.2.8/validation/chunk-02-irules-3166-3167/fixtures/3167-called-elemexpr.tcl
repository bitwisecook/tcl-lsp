proc p {} { return 1 }
when HTTP_REQUEST {
    set a(1) 1; if {$a([call p])} {log local0. o}
}
