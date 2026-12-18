proc extracted_proc {} {
    puts [subst {[info level]}]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
