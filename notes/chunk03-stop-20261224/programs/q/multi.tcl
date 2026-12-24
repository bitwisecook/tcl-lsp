proc p {} {
    set n abc
    regsub b $n X n
    regsub c $n Y n
    puts $n
}
puts [catch p r]$r
