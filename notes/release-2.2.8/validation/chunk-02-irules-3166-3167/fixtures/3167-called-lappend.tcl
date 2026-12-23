proc p {} { return 1 }
when HTTP_REQUEST {
    lappend l [call p]; log local0. $l
}
