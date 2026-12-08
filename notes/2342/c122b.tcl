foreach s {{interp delete {}} {info loaded z} {load {} foo z} {interp recursionlimit z 5}} {
    set ::errorCode NONE
    set c [catch $s m]
    puts [list $c $m $::errorCode]
}
