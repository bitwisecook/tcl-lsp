proc Use {} {
    interp eval vectorCoreChild {puts [set x VALUE]}
}
proc New {} {
    catch {interp delete vectorCoreChild}
    interp create vectorCoreChild
}
New
Use
