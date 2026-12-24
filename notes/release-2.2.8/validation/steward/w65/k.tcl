proc p {n} { upvar 1 $n v; log local0. $v }
when HTTP_REQUEST {
    set v 5
    call p v
}
