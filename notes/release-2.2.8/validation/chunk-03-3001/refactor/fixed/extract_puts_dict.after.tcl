proc extracted_proc {} {
    puts [dict create a 1]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
