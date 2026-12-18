proc extracted_proc {a} {
    puts [expr {$a + 1}]
}

proc g {} {
    set x 1
    extracted_proc $a
    puts $x
}
g
