set max 1114112000 ;# number of codepoints
foreach {key time} {a 1} {
    set pointss [expr {$max/double($time)}]
    puts $pointss
}
