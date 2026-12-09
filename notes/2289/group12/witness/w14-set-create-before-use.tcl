proc Use {} {
    interp eval vectorCoreChild {puts [set x VALUE]}
}
set h [interp create vectorCoreChild]
Use
