if {1} {rename incr plus}
rename plus add
proc p {} {
    set n 41
    add n
    puts $n
}
p
