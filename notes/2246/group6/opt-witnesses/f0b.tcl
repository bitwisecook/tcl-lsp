proc p {s} {
    set x 5
    puts [expr {$x + 1}]
    eval $s
}
p {}
