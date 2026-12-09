proc New {} {
    interp create vectorCoreChild
}
set cmd New
eval $cmd
interp eval vectorCoreChild {puts [set x VALUE]}
