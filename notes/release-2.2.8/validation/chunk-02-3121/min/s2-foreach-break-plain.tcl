proc p {l} {
    foreach {a b} $l break
    puts [list $a $b]
}
p {1 2}
