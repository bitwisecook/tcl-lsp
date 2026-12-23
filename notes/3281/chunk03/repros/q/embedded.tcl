proc p {} {
    set n abc
    puts [regsub b $n X n]
    puts $n
}
puts [catch p r]$r
