proc extracted_proc {} {
    puts [expr {2 * 3}]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
