proc p {} {
    set n abc
    regsub b [set n xbx]$n Y n
    puts $n
}
puts [catch p r]$r
