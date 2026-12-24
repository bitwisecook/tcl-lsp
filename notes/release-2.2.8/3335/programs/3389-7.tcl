proc d {a} {
    set t 0
    foreach t $a {puts x}
    puts $t
}
d {}
puts [catch {d {1 2}}]
