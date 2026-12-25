# `read` and `gets` decode by the channel's encoding, profile and translation,
# count characters, and keep `eof` and `tell` as C does (#2997).
proc fl r {regsub -all {file[0-9]+} $r F r; set r}
encoding system utf-8
set dir /tmp
foreach name {TMPDIR TEMP} {
    if {[info exists env($name)]} {set dir $env($name)}
}
set dat [file join $dir channel_input_[expr {int(rand()*1e9)}]-[clock clicks].dat]
proc wr {bytes} { set f [open $::dat w]; fconfigure $f -translation binary; puts -nonewline $f $bytes; close $f }
proc hx {s} { set o {}; foreach c [split $s {}] { append o [format %x. [scan $c %c]] }; return $o }
proc rd {bytes conf args} {
  wr $bytes
  foreach mode {r r+} {
  set f [open $::dat $mode]
  if {[catch {eval [list fconfigure $f] $conf}]} { puts "no $conf"; close $f; return }
  set out {}
  foreach op $args {
    switch -glob -- $op {
      all { set c [catch {read $f} r] ; if {$c} {lappend out "E:[fl $r] [lindex $::errorCode 1]"} else {lappend out [hx $r]} }
      nn { set c [catch {read -nonewline $f} r] ; lappend out [expr {$c?"E:[fl $r]":[hx $r]}] }
      gets { set l @; set c [catch {gets $f l} r]; lappend out "$c [expr {$c?"E:[fl $r]":$r}] [hx $l]" }
      gets1 { set c [catch {gets $f} r]; lappend out [expr {$c?"E:[fl $r]":[hx $r]}] }
      [0-9]* { set c [catch {read $f $op} r] ; if {$c} {lappend out "E:[fl $r] [lindex $::errorCode 1]"} else {lappend out [hx $r]} }
      tell { lappend out "t[tell $f]" }
      eof { lappend out "e[eof $f]" }
      s* { seek $f [string range $op 1 end]; lappend out seek }
    }
  }
  close $f
  puts "$mode [list $conf] $args: [join $out { | }]"
  }
}
set U "caf\xc3\xa9\n\xe2\x82\xacx\n"
rd $U {-encoding utf-8} 4 tell 2 tell 5 eof tell 1 eof
rd $U {-encoding iso8859-1} 4 tell 2 tell all eof
rd $U {-encoding utf-8} gets tell eof gets tell eof gets eof
rd $U {-encoding iso8859-1} gets eof nn eof
rd $U {-translation binary} gets eof nn eof
rd $U {-encoding ascii} all
rd $U {-encoding cp1252} all
rd "\x80\xe9" {-encoding cp1252} all
rd "\x80\xe9" {-translation binary} all
rd "a\r\nb\rc\nd\r" {-translation auto} all eof
rd "a\r\nb\rc\nd\r" {-translation auto} 2 tell 1 tell 1 all eof
rd "a\r\nb\rc\nd\r" {-translation auto} gets tell gets tell gets eof gets eof gets eof
rd "a\r\nb\rc\nd\r" {-translation crlf} all
rd "a\r\nb\rc\nd\r" {-translation crlf} gets gets eof gets
rd "a\r\nb\rc\nd\r" {-translation crlf} 2 tell 2 1 all
rd "a\r\nb\rc\nd\r" {-translation cr} all
rd "a\r\nb\rc\nd\r" {-translation cr} gets gets gets eof
rd "a\r\nb\rc\nd\r" {-translation lf} gets gets eof gets
rd "a\r\nb\rc\nd\r" {-translation lf} all
rd "a\nb\n\n" {-translation lf} nn eof
rd "a\nb" {} gets eof gets eof gets eof
rd "a\nb" {} 3 eof 1 eof
rd "a\nb" {} 0 eof 10 eof s0 eof 1
rd "ab\xffcd\n\xc3" {-encoding utf-8} all tell all eof
rd "ab\xffcd\n\xc3" {-encoding utf-8} 2 1 tell 1 tell 2
rd "ab\xffcd\n\xc3" {-encoding utf-8} gets tell gets tell eof
rd "ab\ncd\n\xc3" {-encoding utf-8} gets gets gets tell eof gets
rd "ab\ncd\n\xc3" {-encoding utf-8} all eof
rd "a\xf0\x9f\x98\x80b" {-encoding utf-8} 1 1 1 tell all
rd "a\xf0\x9f\x98\x80b" {-encoding utf-8} gets
rd "a\x1ab" {} all eof
rd "a\x00b\x00\n\x00\xac\x20" {-encoding unicode} gets all
rd "a\x00b\x00\n\x00\xac" {-encoding unicode} gets all eof
rd "a\x00\r\x00\n\x00b\x00" {-encoding unicode} gets all
rd "ab\xffcd" {-encoding utf-8 -profile tcl8} all
rd "ab\xffcd" {-encoding utf-8 -profile replace} all
rd "ab\xc3" {-encoding utf-8 -profile replace} all eof
rd "ab\xffcd" {-encoding ascii -profile replace} all
rd "ab\xffcd" {-encoding ascii -profile tcl8} all
rd "ab\xffcd" {-encoding ascii} all tell 1
rd "a\xc3\xa9" {} gets eof
rd "\n\n" {} gets eof gets eof gets eof
file delete $::dat
