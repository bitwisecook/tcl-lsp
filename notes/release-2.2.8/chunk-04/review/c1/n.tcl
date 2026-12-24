### swnl2
proc p {} {
    return ok
    switch 1 {
        2
            break
        1
            {puts one}
    }
}
puts [catch p m]$m
### swq2
proc p {x} {
    set b 1
    foreach i {1 2} {
      set b 1
      if "$x" {puts x} elseif "$b == 2" continue
      puts $i
    }
}
p 0
### unset-try
proc p {} { try {puts a; set r 4} on ok {m opts} {puts $m}; return ok }
puts [p]
