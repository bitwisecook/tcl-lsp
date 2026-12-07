puts [lmap opt {-n -no -noc -noca -nocas -nocase} {regexp $opt -- A a}]
proc echo_tail {word} {return $word}
proc collect {rows} {
    lmap row $rows {
        if {$row eq "skip"} {continue}
        if {$row eq "stop"} {break}
        echo_tail $row
    }
}
puts [collect {a skip b stop unreachable}]
set status [catch {lmap row {one} {regexp {[} $row}} message]
puts [list $status $message]
