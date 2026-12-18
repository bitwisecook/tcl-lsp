proc f {a} {
    puts "L=[info level]"
}
proc g {} {
    f 1
}
g
