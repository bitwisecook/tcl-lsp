proc Use {} {
    interp eval vectorCoreChild {puts [set x VALUE]}
}
proc New {} {
    interp create vectorCoreChild
}
