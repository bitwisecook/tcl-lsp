package require tcltest
namespace import ::tcltest::*
        test shared-1 {} -setup {set prepared 1; set result {}} \
        -body {lappend result $prepared} -cleanup {set value $result; unset prepared result}
