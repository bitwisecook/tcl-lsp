proc p {} {
    set n 1
    set r $n[set n 5]
    puts $r$n
}
puts [catch p r]$r
