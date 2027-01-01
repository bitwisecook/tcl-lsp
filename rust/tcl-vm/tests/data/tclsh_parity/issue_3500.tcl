# #3500: Miscompile on Tcl 8.4 to 8.6: `regexp -all {\Aa} aaa` is folded to 1, but Tcl counts 3 (`\A`, `\m`, `\y` after a resumed search)
puts [regexp -all {\Aa} aaa]
puts [regsub -all {\ma} aaa X]
puts [regexp -inline -indices -start 1 {\ma} aaa]
foreach re {{\Aa} {\ma} {\Ma} {\ya} {\Ya} ^a {(?n)^a} {a\M} {a\Z} {\A} {\m} {\y} {\Y}} {
    foreach s {aaa {a aa} "a\naa"} {
        puts "$re [list $s] [regexp -all $re $s] [regexp -all -inline -indices $re $s] [regsub -all $re $s X] [regexp -inline -indices -start 1 $re $s] [regsub -start 1 $re $s X]"
    }
}
proc compiled s {list [regexp -all {\Aa} $s] [regexp -start 1 {\ma} $s] [regsub -all {\ya} $s X]}
puts [compiled aaa]
