interp create vectorCoreChild
proc New {} {
    interp create vectorCoreChild
}
interp eval vectorCoreChild {puts [set x VALUE]}
