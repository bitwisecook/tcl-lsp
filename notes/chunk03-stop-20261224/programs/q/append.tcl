proc p {} {
    set n 3
    append n $n
    puts $n
}
puts [catch p r]$r
