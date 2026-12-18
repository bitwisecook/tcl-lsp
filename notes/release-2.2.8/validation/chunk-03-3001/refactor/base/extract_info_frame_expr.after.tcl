proc extracted_proc {} {
    puts [expr {[info frame] > 0}]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
