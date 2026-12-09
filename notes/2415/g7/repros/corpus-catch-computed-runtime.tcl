proc setter {} { upvar 1 ei e; set e hi }
proc p {i} {
    set r [catch {$i}]
    puts $ei
}
p setter
