proc New {} {
    catch {interp delete vectorCoreChild}
    interp create vectorCoreChild
}
interp eval vectorCoreChild {puts [set x VALUE]}
