proc f {a} {
    puts [string length abc]
}
proc g {} {
    f 1
}
g
