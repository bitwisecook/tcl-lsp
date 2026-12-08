set targetdir [file normalize [if {[llength $argv] >= 1} {
    lindex $argv 0
} else {
    file join [file dirname [info script]] grill
}]]

file mkdir $targetdir
set foobar [open [file join $targetdir foo_bar.txt] w]
puts $foobar "foo bar"
close $foobar
