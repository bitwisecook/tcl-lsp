set ys {}
set n [gets stdin]
foreach pt {{1 2} {3 4}} {
    if {$n > 2} {
        lappend ys $pt
    } else {
        set ys "s$n"
    }
}
puts $ys
