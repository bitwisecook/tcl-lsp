proc p {} {
    set n abc
    regsub b $n X m
    puts $m$n
}
puts [catch p r]$r
