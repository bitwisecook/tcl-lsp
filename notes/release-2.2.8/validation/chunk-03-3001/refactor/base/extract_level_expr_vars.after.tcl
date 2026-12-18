proc extracted_proc {} {
    set a [expr {[info level] * 2}]; puts $a
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
