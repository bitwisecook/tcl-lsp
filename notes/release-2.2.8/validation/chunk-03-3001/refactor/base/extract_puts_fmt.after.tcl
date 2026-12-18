proc extracted_proc {} {
    puts [format %d 7]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
