rename incr plus
proc p {} {
    rename plus add
    set n 41
    add n
    rename add plus
    puts $n
}
p
