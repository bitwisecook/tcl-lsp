proc p {} { return 1 }
when HTTP_REQUEST {
    set i 0; incr i [call p]; log local0. $i
}
