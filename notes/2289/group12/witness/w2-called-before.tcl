proc New {} {
    catch {interp delete vectorCoreChild}
    interp create vectorCoreChild
}
New
interp eval vectorCoreChild {puts [set x VALUE]}
