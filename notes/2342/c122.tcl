interp create a
foreach s {{interp issafe {a z}} {interp issafe z} {interp eval {a z} {set x}} {interp eval z {set x}} {interp slaves {a z}} {interp delete {a z}} {interp delete z} {interp marktrusted z} {interp hidden z} {interp recursionlimit {a z}} {interp invokehidden z list} {interp create {z y}} {interp alias z foo {} list} {interp alias {} foo z list} {interp target z foo} {interp exists z} {interp share z stdout {}} {interp transfer {} stdout z} {interp limit z time} {interp bgerror z} {interp expose z list} {interp hide z list} {interp debug z} {interp cancel z} {interp aliases z} {interp issafe {a "b c"}} {interp create {"x y" q}} {interp eval "\{" x}} {
    set ::errorCode NONE
    set c [catch $s m]
    puts [list $c $m $::errorCode]
}
