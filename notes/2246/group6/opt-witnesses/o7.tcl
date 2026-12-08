proc p {s} {
    set x 5
    set y [expr {$x * 2}]
    catch $s x
    puts "x=$x y=$y"
}
p {set q 1}
