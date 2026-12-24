proc d {a} {
    set t 0
    foreach t $a {break}
    puts $t
}
d {}
puts [catch {d {1 2}}]
