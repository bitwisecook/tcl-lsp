# Line endings of files, and refused flushes and half-closes.
set name /tmp/channel-lines-[expr {int(rand()*1e9)}]-[clock clicks]
proc t s {
    set status [catch {uplevel #0 $s} result]
    regsub -all {file[0-9]+} $result FILE result
    puts "$s -> $status <[string map {\r R \n N} $result]>"
}
proc source_of bytes {
    set f [open $::name w]
    fconfigure $f -translation binary
    puts -nonewline $f $bytes
    close $f
}
proc reader {translation size} {
    set f [open $::name r]
    fconfigure $f -translation $translation -buffersize $size
    return $f
}
foreach bytes [list "a\r\n\r\nb" "a\rb\r\nc\n\rd" "a\r\r\nb" "a\r\r\r\nb\r\n" "a\rb\r\n" "a\r\r\n\nb\r" "a\r" "\r\n\n" ""] {
    source_of $bytes
    foreach translation {auto crlf cr lf} {
        foreach size {10 4096} {
            set f [reader $translation $size]
            set lines {}
            while {[gets $f line] >= 0} {lappend lines $line [tell $f]}
            lappend lines [eof $f]
            close $f
            set f [reader $translation $size]
            set read {}
            while {![eof $f]} {lappend read [read $f 1]}
            close $f
            puts [string map {\r R \n N} [list $bytes $translation $size $lines $read]]
        }
    }
}
# A return at the end of one read belongs with a line feed that starts the next.
source_of "one\r\n\ntwo\r\nthree"
set f [reader auto 10]
foreach s {{gets $f} {read $f 1} {read $f 3} {gets $f} {gets $f} {close $f}} {t $s}
source_of "one\rtwo\nthree"
set f [reader auto 10]
foreach s {{read $f 4} {read $f 2} {read $f 2} {gets $f}} {t $s}
foreach s {{flush $f} {flush stdin} {flush stdout} {puts $f x} {close $f} {flush $f}} {t $s}
if {[info tclversion] >= 8.6} {
    set f [open $name r]
    foreach s {{close $f write} {close $f read} {close $f}} {t $s}
}
file delete $name
