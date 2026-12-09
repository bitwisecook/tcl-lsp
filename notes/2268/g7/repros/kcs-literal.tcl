proc has {} {
    set seen(x) 1
    return [info exists seen(y)]
}
