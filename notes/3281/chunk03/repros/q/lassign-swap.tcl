proc p {} {
    set a 1
    set b 2
    lassign [list $b $a] a b
    puts $a$b
}
puts [catch p r]$r
