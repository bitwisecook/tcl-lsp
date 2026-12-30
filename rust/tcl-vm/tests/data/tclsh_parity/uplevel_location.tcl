# Where `info frame` places a script run by `uplevel` (#3008).
if {[info tclversion] < 8.5} {puts none; exit}

proc where {label frame} {
    set level [expr {[dict exists $frame level] ? [dict get $frame level] : "none"}]
    puts "$label [dict get $frame type] [dict get $frame line] [dict exists $frame file] $level"
}
proc p {} {
  uplevel 0 {
    where 1 [info frame 0]
  }
  uplevel 1 {
    where 2 [info frame 0]
  }
  uplevel #0 {
    where 3 [info frame 0]
  }
  set s {
    where 4 [info frame 0]
  }
  uplevel 0 $s
  uplevel 1 $s
  q {
    where 5 [info frame 0]
  }
}
proc q {b} {uplevel 1 $b; uplevel 0 $b; uplevel #0 $b}
p
uplevel 0 {
    where 6 [info frame 0]
}
uplevel #0 {
    where 6 [info frame 0]
}
q {
    where 7 [info frame 0]
}
