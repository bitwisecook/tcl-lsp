# Half-closed pipelines.
proc t s {
    set status [catch {uplevel #0 $s} result]
    regsub -all {file[0-9]+} $result FILE result
    puts "$s -> $status <$result>"
}
t {set f [open "|cat" w]; flush $f; close $f}
t {set f [open "|echo a" r]; flush $f}; t {read $f}; t {close $f}
if {[info tclversion] >= 8.6} {
    t {set f [open "|cat" r+]; puts $f [string repeat x 20000]; close $f write; string length [read $f]}
    foreach s {{puts $f x} {flush $f} {close $f write} {close $f read} {close $f}} {t $s}
    t {set f [open "|cat" r+]; close $f read}
    foreach s {{gets $f} {read $f} {close $f read} {close $f write} {close $f}} {t $s}
    t {set f [open "|cat" w]; close $f write}
    t {close $f}
    t {set f [open "|cat" r+]; puts $f one; close $f w; list [gets $f] [gets $f] [eof $f]}
    t {close $f}
}
