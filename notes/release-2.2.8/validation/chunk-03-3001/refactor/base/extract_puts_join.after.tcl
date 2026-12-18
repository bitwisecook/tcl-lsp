proc extracted_proc {} {
    puts [join {a b} ,]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
