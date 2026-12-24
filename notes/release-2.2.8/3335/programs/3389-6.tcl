proc d {a} {
    set t 0
    dict for {t w} $a {break}
    puts $t
}
d {}
puts [catch {d {1 2}}]
