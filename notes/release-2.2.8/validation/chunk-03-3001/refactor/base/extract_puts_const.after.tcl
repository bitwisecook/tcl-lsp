proc extracted_proc {} {
    puts hello
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
