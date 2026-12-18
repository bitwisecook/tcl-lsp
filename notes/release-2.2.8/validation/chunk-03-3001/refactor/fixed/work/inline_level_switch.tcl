proc f {a} {
    switch [info level] {2 {puts two} default {puts other}}
}
proc g {} {
    f 1
}
g
