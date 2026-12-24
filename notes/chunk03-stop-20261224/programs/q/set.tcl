proc p {} {
    set n 3
    set n $n$n
    puts $n
}
puts [catch p r]$r
