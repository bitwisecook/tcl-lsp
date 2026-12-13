package require tcltest
namespace eval ::nativeTest {
    catch {test before {before import} -body {set x 1} -result 1} message
    puts $message
    namespace import ::tcltest::*
    test after {after import} -body {set x 1} -result 1
    puts done
}
