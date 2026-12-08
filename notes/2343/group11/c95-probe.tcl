if {[llength [info commands ::unknown]]} {rename ::unknown {}}
foreach name {{missing_command} {a b} {a]b} {a"b} {a\b}} {
    set rc [catch {$name} message]
    puts [list $rc $message $::errorCode]
}
proc ::unknown {args} {error boom override {CUSTOM X}}
set rc [catch {missing_command} message]
puts [list $rc $message $::errorCode]
