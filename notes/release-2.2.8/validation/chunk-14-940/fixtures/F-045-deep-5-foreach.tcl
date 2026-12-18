set out {}
foreach a {1 2} {
    foreach b {1 2} {
        foreach c {1 2} {
            foreach d {1 2} {
                foreach e {1 2} {
                    if {($a + $b + $c + $d + $e) % 2} {lappend out $e}
                }
            }
        }
    }
}
puts [llength $out]
