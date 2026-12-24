# line numbers through info frame and errorInfo
set a 1; set b 2

proc p {} {
    set x 1; set y [
        dict get [info frame 0] line]
    list $y [dict get [info frame 0] line] \
        [dict get [info frame 0] line]
}
puts [p]
puts [dict get [info frame 0] line]; puts [dict get [info frame 0] line]
eval {

  puts [dict get [info frame 0] line]
  puts [dict get [info frame 0] type]; puts \
      [dict get [info frame 0] line]
}
set s "set q 1\n\nputs \[dict get \[info frame 0\] line\]; set z 2\n# c\nputs \[dict get \[info frame 0\] line\]\nerror boom"
puts [catch $s m]; puts $m; puts $errorInfo
foreach i {1 2} {
   puts [dict get [info frame 0] line]
}
catch { set k 1
  set j 2; nosuch
}
puts $errorInfo
