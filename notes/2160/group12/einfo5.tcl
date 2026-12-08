proc t4 {} {
    foreach a {1 2 3} {
        set r [lmap b {x y} { if {$b eq "y"} { continue }; set b }]
    }
}
t4
