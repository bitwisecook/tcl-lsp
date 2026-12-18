puts "FXMARK 42_2415__repros_corpus-zip-locateend"
proc core {path fdv} { upvar 1 $fdv fd; set fd [open $path r]; error boom }
proc locate {path} {
    if {[set code [catch {
        core $path fd
    } result]]} {
        close $fd
        return -code $code $result
    }
    return $result
}
puts [catch {locate [info script]} m]; puts $m
