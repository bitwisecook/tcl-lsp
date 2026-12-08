set l {a b c}
set i [string length $argv0]
if {$i >= 5} {
    puts "<[lindex $l $i]>"
    puts [lindex $l $i]
}
