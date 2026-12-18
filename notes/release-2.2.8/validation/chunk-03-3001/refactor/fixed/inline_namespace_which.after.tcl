proc f {a} {
    puts [namespace which -command f]
}
proc g {} {
    puts [namespace which -command f]
}
g
