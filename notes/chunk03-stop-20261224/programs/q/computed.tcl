proc p {} {
    set n abc
    set o $n
    regsub b $o X o
    puts $o$n
}
puts [catch p r]$r
