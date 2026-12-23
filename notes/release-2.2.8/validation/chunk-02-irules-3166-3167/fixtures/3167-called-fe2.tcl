proc p {} { return 1 }
when HTTP_REQUEST {
    foreach {x y} "[call p] 2" {log local0. $x$y}
}
