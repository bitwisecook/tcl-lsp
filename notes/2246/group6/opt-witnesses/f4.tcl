proc p {s} {
    set x 5
    set y [expr {$x + 1}]
    if {[catch $s x]} { puts "caught x=$x" }
    puts "y=$y x=$x [expr {$x + 1}]"
}
p {error boom}
p {set z 7}
