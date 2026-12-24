proc p {} {
    upvar 1 zz n
    set n abc
    regsub b $n X n
    puts $n
}
puts [catch p r]$r
