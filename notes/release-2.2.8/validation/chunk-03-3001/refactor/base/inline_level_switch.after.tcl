proc f {a} {
    switch [info level] {2 {puts two} default {puts other}}
}
proc g {} {
    switch [info level] {2 {puts two} default {puts other}}
}
g
