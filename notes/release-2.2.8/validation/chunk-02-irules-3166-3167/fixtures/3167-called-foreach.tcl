proc p {} { return 1 }
when HTTP_REQUEST {
    foreach x [call p] {log local0. $x}
}
