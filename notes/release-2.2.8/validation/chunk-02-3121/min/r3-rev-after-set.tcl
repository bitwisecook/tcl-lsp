proc p {} {
    set key a
    puts [list [incr cnt($key)] $x]
    set x 1
}
p
