# usage: tclshX truth_runner.tcl file ; runs each complete top-level command under catch; errors -> @@err
namespace eval ::__t {
    proc run {path} {
        set f [open $path]; set src [read $f]; close $f
        set buf ""
        foreach line [split $src "\n"] {
            append buf $line "\n"
            if {[info complete $buf]} {
                if {[string trim $buf] ne ""} {
                    if {[catch {uplevel #0 $buf} err]} {puts "@@err [string map {"\n" " "} $err]"}
                }
                set buf ""
            }
        }
    }
}
::__t::run [lindex $argv 0]
