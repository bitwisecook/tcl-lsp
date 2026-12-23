rename lset l1
rename l1 put
proc p {} {
    set n {a b c}
    put n 1 X
    puts $n
}
p
