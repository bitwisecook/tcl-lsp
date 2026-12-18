set ys {a b}
foreach i {1 2 3 4 5} {
    if {![catch {expr {10 / ($i - 3)}} r]} {
        lset ys 0 $i
    }
}
puts $ys
