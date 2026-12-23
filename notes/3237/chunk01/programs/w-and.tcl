rename regexp match
proc p {} {
    set n 41
    set f 0
    if {$f && [match b abc n]} {puts y}
    puts $n
}
p
