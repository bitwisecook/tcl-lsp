package require tcltest
namespace import ::tcltest::*
proc New {} {
    catch {interp delete vectorCoreChild}
    interp create vectorCoreChild
    interp eval vectorCoreChild [list set auto_path $::auto_path]
}
test v-1 {} -setup { New } -body {
    interp eval vectorCoreChild {set x VALUE}
} -result VALUE
cleanupTests
