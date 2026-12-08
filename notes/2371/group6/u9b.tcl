proc p {} {
    catch {puts $x} m
    puts $m
}
p
