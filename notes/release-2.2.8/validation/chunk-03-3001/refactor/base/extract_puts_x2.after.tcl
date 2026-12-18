proc extracted_proc {} {
    puts one; puts two
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
