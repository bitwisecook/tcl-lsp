proc p {} {
    set n 1
    puts [list [set n 5] $n]
    puts $n
}
puts [catch p r]$r
