interp create a
foreach s {{interp issafe {a z}} {interp issafe z} {interp eval {a z} {set x}} {interp slaves {a z}} {interp delete {a z}} {interp marktrusted z} {interp hidden z} {interp recursionlimit {a z}} {interp invokehidden z list}} {
    catch $s m
    puts [list $m $::errorCode]
}
