proc extracted_proc {} {
    puts [info frame]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
