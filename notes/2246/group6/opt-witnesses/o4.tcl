proc p {n} {
    set d {a 0}
    set i 0
    while {$i < $n} {
        puts "iter $i d=$d"
        dict with d {incr a}
        incr i
    }
    puts "final d=$d"
}
p 3
