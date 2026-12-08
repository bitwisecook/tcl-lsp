proc p {n} {
    set x 1
    while {$n > 0} {
        puts [expr {$x + 1}]
        catch {incr n -1; expr {$n * 10}} x
    }
    puts "end x=$x"
}
p 2
