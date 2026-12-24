proc p {} {
    set n abc
    puts a
    regsub b $n X n
    puts $n
}
puts [catch p r]$r
