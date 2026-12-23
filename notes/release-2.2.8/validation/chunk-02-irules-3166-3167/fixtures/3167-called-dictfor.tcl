proc p {} { return 1 }
when HTTP_REQUEST {
    dict for {k w} [call p] {log local0. $k$w}
}
