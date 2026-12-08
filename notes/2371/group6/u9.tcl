proc p {} {
    set x 1
    unset x
    catch {puts $x} m
    puts $m
}
p
