set fixture [lindex $argv 0]
set helper [lindex $argv 1]
if {$helper eq {}} {
    set argv {}
    set argc 0
    source $fixture
} else {
    set argv [list $fixture]
    set argc 1
    source $helper
}
::tcltest::cleanupTests
