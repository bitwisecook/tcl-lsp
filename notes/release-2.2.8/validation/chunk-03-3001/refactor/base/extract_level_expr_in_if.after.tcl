proc extracted_proc {} {
    if {[expr {[info level]}] > 0} {puts yes}
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
