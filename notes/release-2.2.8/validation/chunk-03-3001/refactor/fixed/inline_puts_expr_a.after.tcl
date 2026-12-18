proc f {a} {
    puts [expr {$a + 1}]
}
proc g {} {
    puts [expr {1 + 1}]
}
g
