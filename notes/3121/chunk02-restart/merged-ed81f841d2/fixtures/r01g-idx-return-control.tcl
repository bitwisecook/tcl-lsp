proc p {} {
    set key a
    return [incr cnt($key)]
}
p
