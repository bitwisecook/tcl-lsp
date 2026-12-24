proc h {n m} { upvar 1 $n v; set v 1 }
proc p {} {
    catch {h a [error x]}
    puts $a
}
p
