proc p {} {
    set d {a 1 b 2}
    set copy $d
    dict update d a x b y {set x 10; unset y}
    puts "copy=$copy d=$d"
    puts [string length $copy]
}
p
