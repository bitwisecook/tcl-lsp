proc extracted_proc {} {
    puts [expr {[info level] == 2}]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
