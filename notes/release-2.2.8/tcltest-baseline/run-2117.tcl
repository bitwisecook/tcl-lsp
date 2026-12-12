proc someProc {} {return ok}
proc assert {condition message} {
    if {![uplevel 1 [list expr $condition]]} {error $message}
}
set report [lindex $argv 0]
set argv {}
set argc 0
::source $report
