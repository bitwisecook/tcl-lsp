rename scan sc
proc p {} {
    set n 41
    if {[sc 7 %d n]} {puts $n}
    puts $n
}
p
