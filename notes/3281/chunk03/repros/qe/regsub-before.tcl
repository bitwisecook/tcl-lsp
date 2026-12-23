proc p {} {
    set n abc
    puts $n[regsub b $n X n]
    puts $n
}
puts [catch p r]$r
