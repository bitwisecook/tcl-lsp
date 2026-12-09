proc Use {} {
    interp eval vectorCoreChild {puts [set x VALUE]}
}
interp eval otherChild {puts [set x VALUE]}
