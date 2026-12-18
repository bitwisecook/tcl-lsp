proc f {a} {
    puts [expr {$a + 1}]
}
proc g {} {
    f 1
}
g
