proc show {a b} {upvar 1 n x; puts $x; string compare $a $b}
proc p {} {
    set n 1
    puts [lsort -command show {b a}]
    set n 7
    puts $n
}
proc q {f} {
    set n 1
    apply $f
    set n 7
    puts $n
}
proc r {} {
    set n 1
    puts [lsort -command string {b a}]
    set n 7
    puts $n
}
