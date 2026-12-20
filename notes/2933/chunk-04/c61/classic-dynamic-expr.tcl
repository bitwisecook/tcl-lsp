proc arithmetic {maximum minimum half} {
    puts [list add [expr {$maximum + 1}]]
    puts [list subtract [expr {$minimum - 1}]]
    puts [list multiply [expr {$half * 2}]]
    puts [list negate [expr {-$minimum}]]
    puts [list division [expr {$minimum / -1}]]
}
arithmetic 9223372036854775807 -9223372036854775808 4611686018427387904
