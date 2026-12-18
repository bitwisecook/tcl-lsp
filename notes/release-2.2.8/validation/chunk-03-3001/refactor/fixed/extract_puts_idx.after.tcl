proc extracted_proc {} {
    puts [lindex {a b c} 1]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
