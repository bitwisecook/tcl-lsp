proc p {} {
    set key a
    puts [list [incr cnt($key)] $x]
}
p
