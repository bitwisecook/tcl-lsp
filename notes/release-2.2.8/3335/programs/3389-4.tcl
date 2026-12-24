proc d {a} {
    set t 0
    foreach t $a {puts x; break}
    puts $t
}
d {}
puts [catch {d {1 2}}]
