proc f {a} {
    puts one; puts two
}
proc g {} {
    f 1
}
g
