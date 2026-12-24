proc p {} {
    set n 1
    puts $n[set n 5]
    puts $n
}
puts [catch p r]$r
