proc p {} {
    set n abc
    regsub b xbx X n
    puts $n
}
puts [catch p r]$r
