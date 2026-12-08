proc p {s} {
    set x 5
    puts [expr {$x + 1}]
    catch $s x
    puts "x=$x"
    puts [expr {$x + 1}]
}
p {set q 41}
