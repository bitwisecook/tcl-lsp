proc p {} { return 1 }
when HTTP_REQUEST {
    set x [expr {[call p]+1}]; log local0. $x
}
