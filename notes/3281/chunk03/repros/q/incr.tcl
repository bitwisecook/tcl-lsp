proc p {} {
    set n 3
    incr n $n
    puts $n
}
puts [catch p r]$r
