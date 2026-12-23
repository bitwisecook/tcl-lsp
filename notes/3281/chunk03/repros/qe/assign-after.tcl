proc p {} {
    set n 1
    set r [set n 5]$n
    puts $r$n
}
puts [catch p r]$r
