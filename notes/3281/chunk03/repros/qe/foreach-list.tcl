proc p {} {
    set n {1 2}
    foreach i [list $n [set n 5]] {puts $i}
    puts $n
}
puts [catch p r]$r
