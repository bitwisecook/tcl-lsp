proc p {} {
    set n 42
    scan $n %d n
    puts $n
}
puts [catch p r]$r
