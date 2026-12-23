proc p {} {
    set n k
    array set n2 [list $n 1]
    puts $n2(k)
}
puts [catch p r]$r
