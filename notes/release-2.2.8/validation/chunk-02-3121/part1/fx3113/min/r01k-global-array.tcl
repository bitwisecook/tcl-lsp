proc p {} {
    set key a
    puts [incr ::cnt($key)]
}
p
