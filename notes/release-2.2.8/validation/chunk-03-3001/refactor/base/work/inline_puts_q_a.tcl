proc f {a} {
    puts "x=$a"
}
proc g {} {
    f 1
}
g
