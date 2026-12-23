rename array arr
proc p {} {
    set n(a) 41
    puts [arr set n {a 5}]
    puts $n(a)
}
p
