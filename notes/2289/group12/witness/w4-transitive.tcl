proc New {} {
    interp create vectorCoreChild
}
proc Setup {} { New }
Setup
interp eval vectorCoreChild {puts [set x VALUE]}
