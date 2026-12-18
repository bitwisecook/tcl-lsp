proc f {a} {
    puts [namespace which -command f]
}
proc g {} {
    f 1
}
g
