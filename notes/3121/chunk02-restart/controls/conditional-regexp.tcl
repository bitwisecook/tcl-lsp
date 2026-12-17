proc p {line} {
    regexp {a} $line m
    puts [list $m [set n 1]]
}
p b
