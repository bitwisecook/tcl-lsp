proc d {a} {
    set t 0
    foreach t $a {error x}
    puts $t
}
d {}
puts [catch {d {1 2}}]
