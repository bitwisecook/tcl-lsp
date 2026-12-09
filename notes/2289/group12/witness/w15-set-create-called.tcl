proc New {} {
    set h [interp create vectorCoreChild]
}
New
interp eval vectorCoreChild {puts [set x VALUE]}
