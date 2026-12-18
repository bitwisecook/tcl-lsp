proc p {} {
    set key a
    lappend res [incr cnt($key)]
}
p
