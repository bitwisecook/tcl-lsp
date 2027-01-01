# `open "|command"`: reading, writing, both, half-closing and what `close` reports
set d /tmp/tcl_lsp_open_pipelines[pid]
file mkdir $d
set home [pwd]
cd $d
proc t {args} {
  global errorCode; set errorCode NONE
  set c [catch {uplevel #0 $args} r]
  regsub {(CHILD[A-Z]+) [0-9]+} $errorCode {\1 PID} e
  regsub -all {file[0-9]+} $r FILE r; regsub -all {file[0-9]+} $e FILE e
  puts [list $c $r $e]
}
proc o {args} {
  global f errorCode; set errorCode NONE
  if {[catch {eval [list open] $args} f]} {puts [list open $args failed $f $errorCode]; return 0}
  return 1
}
puts read
o "|echo hi"; t gets $f; t eof $f; t gets $f; t eof $f; t tell $f; t seek $f 0; t puts $f x; t close $f
o "|echo a | tr a b" r; t read $f; t llength [pid $f]; t close $f
o "|sh -c {echo o; echo e >&2}"; t read $f; t close $f
o "|sh -c {echo o; exit 3}"; t read $f; t close $f
o "|sh -c {echo o; echo e >&2; exit 3}"; t read $f; t close $f
o {|sh -c {kill -9 $$}}; t read $f; t close $f
o "|sh -c {printf 'a\\r\\nb\\n\\n'}"; t gets $f; t gets $f; t gets $f; t gets $f; t close $f
o "|printf abcdef"; t read $f 2; t read $f 2; t read $f 9; t eof $f; t close $f
o "|printf abc"; t fconfigure $f -blocking; t fconfigure $f -buffering;t fconfigure $f -translation; t fconfigure $f; t read $f; t close $f
puts write
o "|cat > w1" w; t puts $f hello; t gets $f; t fconfigure $f; t close $f; t exec cat w1
o "|sh -c {cat; echo e >&2} > w2" w; t puts $f hello; t close $f; t exec cat w2
puts both
o "|cat" r+; t puts $f one; t flush $f; t gets $f; t puts $f two; t flush $f; t gets $f; t fconfigure $f;  t close $f
if {[info tclversion] >= 8.6} {o "|cat" r+; t puts $f one; t close $f w; t read $f; t eof $f; t puts $f x; t close $f w; t close $f}
if {[info tclversion] >= 8.6} {o "|cat" r+; t close $f r; t gets $f; t close $f w; t close $f}
if {[info tclversion] >= 8.6} {o "|sort" w+; t puts $f b\na; t close $f write; t read $f; t close $f read; t close $f}
puts errors
o "|"; o "|{"; o "|nosuch"; o "|echo a > x1"; o "|echo a > x1" w; catch {close $f}; o "|cat < /dev/null" w; o "|cat < nofile"
o "|cat |"; o "|echo a" foo; o "|echo a &" r; catch {t read $f; t close $f}; o "| echo a" rb; t fconfigure $f -translation; t read $f; t close $f
o "|echo a" {RDONLY}; t read $f; t close $f
o "|true" w; after 100; t puts $f [string repeat x 100000]; t close $f
o "|printf {\\303\\251}"; fconfigure $f -encoding utf-8; t string length [read $f]; t close $f
o "|echo a"; t exec cat <@$f; t close $f
o "|cat > w3" w; t exec echo a >@$f; t close $f; t exec cat w3
set f [open "|echo hi" r]
puts [string is integer -strict [pid $f]]
puts [expr {[pid $f] == [pid]}]
puts [gets $f]
close $f
cd $home
file delete -force $d
