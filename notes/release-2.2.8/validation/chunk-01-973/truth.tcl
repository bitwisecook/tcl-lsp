# Ground-truth runner.  Usage: tclshX.Y truth.tcl file1.tcl ?file2.tcl ...?
# Evaluates each top-level command of each file in order with catch, so a failing
# top-level call does not abort the rest; `unknown` is wrapped so every
# "invalid command name" is attributed to the last executed `mark N name`.
set ::__cur 0
set ::__marks {}
set ::__unk {}
set ::__errs {}
proc unknown {args} {
    set n [lindex $args 0]
    lappend ::__unk [list $::__cur $n]
    return -code error "invalid command name \"$n\""
}
proc bgerror {m} {lappend ::__errs "bg: $m"}
proc __run {path} {
    set f [open $path]
    set src [read $f]
    close $f
    set buf ""
    foreach line [split $src "\n"] {
        append buf $line "\n"
        if {[info complete $buf]} {
            if {[string trim $buf] ne ""} {
                set ::__cur 0
                if {[catch {uplevel #0 $buf} err]} {
                    lappend ::__errs "\[$::__cur\] [string map {"\n" " "} $err]"
                }
            }
            set buf ""
        }
    }
}
foreach __p $argv {__run $__p}
update
puts "@@marks [join $::__marks " "]"
foreach u $::__unk {
    puts "@@unk \[[lindex $u 0], \"[string map {\\ \\\\ \" \\\"} [lindex $u 1]]\"\]"
}
foreach e $::__errs {puts "@@err $e"}
