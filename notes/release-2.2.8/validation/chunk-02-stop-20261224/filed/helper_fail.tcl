proc bad {} { error no }
proc h {n} { bad; upvar 1 $n v; set v 1 }
proc p {} {
    catch {h a}
    puts $a
}
p
