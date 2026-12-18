proc f {a} {
    puts [trace info variable x]
}
proc g {} {
    f 1
}
g
