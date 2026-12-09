proc has {k} {
    set seen(x) 1
    return [info exists seen($k)]
}
