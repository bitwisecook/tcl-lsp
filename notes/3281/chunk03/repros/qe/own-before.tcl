proc p {} {
    set n abc
    regsub b $n[set n xbx] Y n
    puts $n
}
puts [catch p r]$r
