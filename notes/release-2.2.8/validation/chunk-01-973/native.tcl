# Statement-by-statement runner for minimal repros: prints "ok|err  <first line of statement> => result".
proc __run {path} {
    set f [open $path]; set src [read $f]; close $f
    set buf ""; set n 0
    foreach line [split $src "\n"] {
        incr n
        append buf $line "\n"
        if {[info complete $buf]} {
            if {[string trim $buf] ne ""} {
                set rc [catch {uplevel #0 $buf} res]
                set first [lindex [split [string trim $buf] "\n"] 0]
                puts "[format %-3d $n] [expr {$rc ? "ERR" : "ok "}] $first [expr {$rc ? "=> $res" : ""}]"
            }
            set buf ""
        }
    }
}
foreach p $argv {__run $p}
