proc extracted_proc {} {
    set l [list [info level]]; puts $l
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
