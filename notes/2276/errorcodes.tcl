interp create a
foreach s {{interp create {q r}} {interp create "a \{"} {interp create a} {interp exists {a z}} {interp issafe {a z}}} {
    catch $s m o
    puts [list $m [dict get $o -errorcode]]
}
