proc extracted_proc {} {
    puts [namespace which -command f]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
