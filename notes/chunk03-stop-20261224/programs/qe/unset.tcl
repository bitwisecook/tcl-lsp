proc p {} {
    set n 1
    puts $n[unset n]
    puts [info exists n]
}
puts [catch p r]$r
