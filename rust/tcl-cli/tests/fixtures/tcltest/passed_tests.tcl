# tclsh passed_tests.tcl TEST-FILE OUTPUT
#
# Source TEST-FILE and write `OUTCOME LINE LINE-COUNT` for each of its `test`
# calls. The outcome is read from a trace on tcltest's own counters, so the
# tests run as they do without it.
package require tcltest 2
namespace import -force ::tcltest::*
namespace eval ::passedTests {
    variable file [file normalize [lindex $::argv 0]]
    variable output [open [lindex $::argv 1] w]
    proc record {array outcome operation} {
        variable file
        variable output
        for {set level [info frame]} {$level > 0} {incr level -1} {
            set frame [info frame $level]
            if {[dict exists $frame file] && [dict get $frame file] eq $file} {
                set count [llength [split [dict get $frame cmd] \n]]
                puts $output "$outcome [dict get $frame line] $count"
                flush $output
                return
            }
        }
    }
    trace add variable ::tcltest::numTests write ::passedTests::record
}
set argv0 $::passedTests::file
set argv {}
source $argv0
