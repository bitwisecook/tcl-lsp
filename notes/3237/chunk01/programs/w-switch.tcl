rename regexp match
proc p {} {
    set n 41
    switch [match b abc n] {1 {puts one}}
    puts $n
}
p
