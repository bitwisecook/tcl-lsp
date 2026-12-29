# #3026: Implement Tcl array search subcommands in both runtimes
array set values {first 1 second 2}
puts [list array [array exists values] [lsort [array names values]]]
set code [catch {array startsearch values} search]
if {$code} {
    puts [list start $code $search]
} else {
    puts [list start $code [regexp {^s-[0-9]+-values$} $search]]
    set elements {}
    while {[array anymore values $search]} {
        lappend elements [array nextelement values $search]
    }
    puts [list scanned [lsort $elements] [array anymore values $search]]
    puts [list finish [catch {array donesearch values $search} result] $result]
    puts [list retired [catch {array anymore values $search} result] $result]
}
