proc extracted_proc {} {
    puts [lindex {a b c} [info level]]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
