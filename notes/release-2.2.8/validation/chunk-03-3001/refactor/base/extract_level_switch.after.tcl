proc extracted_proc {} {
    switch [info level] {2 {puts two} default {puts other}}
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
