proc New {} {
    set h [interp create vectorCoreChild]
}
interp eval vectorCoreChild {puts [set x VALUE]}
