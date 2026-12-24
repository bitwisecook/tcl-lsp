proc p {} {
    set n abc
    set r [regsub b $n X n]
    puts $r$n
}
puts [catch p r]$r
