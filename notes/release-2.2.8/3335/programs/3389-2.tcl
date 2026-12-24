proc d {a} {
    set t 0
    foreach t $a {return}
    puts $t
}
d {}
puts [catch {d {1 2}}]
