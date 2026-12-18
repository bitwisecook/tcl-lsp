proc f {a} {
    uplevel 1 {puts hi}
}
proc g {} {
    f 1
}
g
