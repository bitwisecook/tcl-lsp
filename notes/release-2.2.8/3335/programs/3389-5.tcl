proc d {a} {
    set t 0
    foreach {t u} $a {break}
    puts $t
}
d {}
puts [catch {d {1 2}}]
