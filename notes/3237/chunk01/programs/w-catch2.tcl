rename lassign la
proc p {} {
    set c old
    set b(1) 1
    set r [catch {la {x y z} a b c} m]
    puts $r,$c
}
p
