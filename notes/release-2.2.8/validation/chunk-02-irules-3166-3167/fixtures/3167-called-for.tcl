proc p {} { return 1 }
when HTTP_REQUEST {
    for {set i [call p]} {$i<[call p]} {incr i} {log local0. $i}
}
