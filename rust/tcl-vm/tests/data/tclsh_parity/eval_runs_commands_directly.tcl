# 8.5 evaluates the commands of an `eval` script one by one (#3796).
if {[catch {info frame 0}]} {
    puts "no info frame"
    exit
}
proc show {frame} {
    set out {}
    foreach key {type line proc cmd} {
        if {[dict exists $frame $key]} {lappend out [dict get $frame $key]}
    }
    return $out
}
eval {
  set b x
  switch x {x {
    puts [dict get [info frame 0] line]
  }}
  uplevel 0 {
    puts [dict get [info frame 0] line]
  }
  switch -exact -- x {x {
    puts [show [info frame 0]]
  } y {}}
  switch -exact -- x x {
    puts [show [info frame 0]]
  } y {}
  uplevel #0 {
    puts [show [info frame 0]]
  }
  if 1 {
    uplevel #0 {
      puts [show [info frame 0]]
    }
    switch x {x {
      puts [show [info frame 0]]
    }}
  }
}
proc g {} {eval {
  switch x {x {
    puts [show [info frame 0]]
  }}
  uplevel 1 {
    puts [show [info frame 0]]
  }
}}
g
catch {eval {
  set b x
  switch x {x {
    error a
  }}
}}
puts $errorInfo
proc q {} {eval {
  set b x
  switch -- x y {} x {
    error a
  }
}}
catch q; puts $errorInfo
catch {eval {
  foreach a 1 {
    if 1 {
      switch a a {
         error b
      }
    }
  }
}}
puts $errorInfo
catch {eval {
  for {set i 0} {$i<1} {incr i} {
    while 1 {
      switch a {a {
         error b
      }}
    }
  }
}}
puts $errorInfo
