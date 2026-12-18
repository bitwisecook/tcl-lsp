proc g {} {
    set x 1
    switch [info level] {2 {puts two} default {puts other}}
    puts $x
}
g
