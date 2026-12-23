proc q {a} { return $a }
when HTTP_REQUEST {
    if {[call q $v]} {log local0. o}
}
