# Reads back a file of mixed line endings; the test sets `p` to its path.
set f [open $p w]
fconfigure $f -translation lf
puts -nonewline $f "a\rb\r\nc\nd\r\nXy"
close $f
set r {}
foreach t {auto crlf cr lf} {
    set f [open $p]
    fconfigure $f -translation $t -eofchar X
    lappend r [gets $f] [tell $f] [read $f 3] [tell $f]
    fconfigure $f -eofchar {}
    lappend r [eof $f] [read $f]
    close $f
}
# Before 9.0 a channel writes its end character when it closes.
set f [open $p w]
fconfigure $f -eofchar Z
puts -nonewline $f abc
close $f
lappend r [file size $p]
set f [open $p]
fconfigure $f -eofchar b
lappend r [gets $f] [eof $f] [gets $f line] $line
close $f
file delete $p
string map [list \r <R> \n <N>] $r
