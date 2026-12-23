proc p {} {
    set n 1
    lappend r $n [set n 5]
    puts $r$n
}
puts [catch p r]$r
