proc extracted_proc {} {
    puts [namespace current]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
