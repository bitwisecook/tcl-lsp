proc p {} {
    set n 3
    lappend n $n
    puts $n
}
puts [catch p r]$r
