proc extracted_proc {} {
    puts [lsort {c b a}]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
