proc p {} {
    set x 1
    if {[info exists x]} {
        unset x
        catch {puts $x} m
        puts $m
    }
}
p
