proc extracted_proc {} {
    puts [list a b c]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
