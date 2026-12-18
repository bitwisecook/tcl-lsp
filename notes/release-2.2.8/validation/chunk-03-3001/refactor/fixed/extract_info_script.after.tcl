proc extracted_proc {} {
    puts [file tail [info script]]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
