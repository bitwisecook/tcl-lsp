proc p {} { return 1 }
when HTTP_REQUEST {
    set x [call p]; log local0. $x
}
