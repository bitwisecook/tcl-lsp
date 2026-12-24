set rc [catch {nosuch} m]
puts [list $rc $m $::errorCode]
if {$tcl_version >= 8.5} {
    set rc [catch {nosuch} m o]
    puts [list $rc [dict get $o -errorcode]]
}
if {[llength [info commands ::unknown]]} {rename ::unknown {}}
foreach name {{missing_command} {a b} {a]b} {a"b} {a\b}} {
    set rc [catch {$name} message]
    puts [list $rc $message $::errorCode]
}
namespace eval ::source_ns {namespace export original; proc original {} {return ok}}
namespace eval ::import_ns {namespace import ::source_ns::original}
puts [list initial [::import_ns::original]]
rename ::source_ns::original {}
set rc [catch {::import_ns::original} message]
puts [list stale $rc $message $::errorCode]
proc ::unknown {args} {error boom override {CUSTOM X}}
set rc [catch {missing_command} message]
puts [list $rc $message $::errorCode]
