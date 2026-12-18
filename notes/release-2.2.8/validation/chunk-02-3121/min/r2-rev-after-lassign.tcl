proc p {} {
    set key a
    puts [list [incr cnt($key)] $x]
    lassign {1 2} x other
}
p
