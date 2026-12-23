rename info i1
rename i1 inf
proc p {} {
    set n 41
    puts [inf exists n]
    if {[inf exists n]} {puts yes}
}
p
