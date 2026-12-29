# Closing one side of a channel, `chan pending`, `chan truncate` and what the
# counts and buffer sizes may be.
set name /tmp/channel-parity-[expr {int(rand()*1e9)}]-[clock clicks]
proc t s {
    set ::errorCode NONE
    set status [catch {uplevel #0 $s} result]
    regsub -all {file[0-9]+} $result FILE result
    regsub -all {file[0-9]+} $::errorCode FILE code
    if {[string length $result] > 80} {set result [string length $result]}
    puts "$s -> $status $result [expr {$status ? $code : {}}]"
}
set f [open $name w+]; puts $f [string repeat "abc\n" 3000]; flush $f; seek $f 0
foreach s {{close $f read} {eof $f} {gets $f} {puts $f x} {close $f write} {close $f} {close $f} } {t $s}
set f [open $name w+]; puts $f [string repeat "abc\n" 3000]; flush $f; seek $f 0
foreach s {{chan pending input $f} {gets $f} {chan pending input $f} {read $f 4091} {chan pending input $f} {read $f 1} {chan pending input $f} {read $f 1} {chan pending input $f} {read $f 7900} {chan pending input $f} {seek $f 0} {chan pending input $f} {chan pending output $f} {puts $f abcd} {flush $f} {chan pending output $f} {chan truncate $f 10} {file size $name} {chan truncate $f} {tell $f} {file size $name} {chan truncate $f 1x} {close $f}} {t $s}
set f [open $name r]
foreach s {{gets $f} {chan pending input $f} {chan pending output $f} {chan truncate $f 0} {chan pending i $f} {chan pending {} $f} {close $f w} {close $f r} {close $f} } {t $s}
set f [open $name w]; t {close $f write}
t {close $f}
set f [open $name r]
foreach s {{read $f x} {read $f -1} {read $f nonewline} {read $f nonew} {read $f 1.5} {read $f 5000000000} {read $f 0x2} {read $f 99999999999999999999} {fconfigure $f -buffersize x} {fconfigure $f -buffersize 5} {fconfigure $f -buffersize} {fconfigure $f -buffersize 2000000} {fconfigure $f -buffersize} {fconfigure $f -buffersize 100} {fconfigure $f -buffersize} {fconfigure $f -buffersize -1} {fconfigure $f -buffersize} {fconfigure $f -buffering x} {fconfigure $f -blocking x} {close $f x}} {t $s}
catch {close $f}
file delete $name
