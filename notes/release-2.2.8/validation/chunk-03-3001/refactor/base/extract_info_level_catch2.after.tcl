proc extracted_proc {} {
    puts [catch {info level 5} r]
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
