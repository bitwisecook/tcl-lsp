proc New {} {
    interp create vectorCoreChild
}
proc Setup {} { New }
interp eval vectorCoreChild {puts [set x VALUE]}
