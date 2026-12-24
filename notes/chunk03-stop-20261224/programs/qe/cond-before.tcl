proc p {} {
    set n 1
    if {$n + [set n 5] > 5} {puts yes}
    puts $n
}
puts [catch p r]$r
