proc extracted_proc {} {
    while {[info level] > 5} {}; puts done
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
