proc New {} {
    interp create vectorCoreChild
}
catch {interp eval vectorCoreChild {set x VALUE}} r; puts $r
New
interp eval vectorCoreChild {puts [set x VALUE]}
