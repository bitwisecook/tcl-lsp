proc p {} {
    set n abc
    binary scan $n a1 n
    puts $n
}
puts [catch p r]$r
