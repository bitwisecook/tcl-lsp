# The line of an error in a `switch` body that patterns share with `-` (#3829).
catch {eval {
    switch a {a - b {
        error x
    }}
}}
puts $errorInfo
proc p {} {
    switch a {a - b {
        error x
    }}
}
catch p
puts $errorInfo
proc p {} {

    set b 1
    switch a {
      c {} 
      a - b {
        set x 1

        error x
    }}
}
catch p
puts $errorInfo
proc q {} {
    set b 1
    switch a c {} a - b {
        set x 1
        error x
    }
}
catch q
puts $errorInfo
proc r {} {
    set b 1
    switch a {c {} a - b {
        set x 1
        if {$x} {
           foreach a 1 {

             error x}}}
    }
}
catch r
puts $errorInfo
proc s {} {
    set b 1
    switch -exact a {c {} a - b {
        error x
        break
    } default {}}
    }
catch s
puts $errorInfo
proc t {} {
    set b 1
    switch x {
      c {}
      x - b {
        # two
        switch y {y - z {

           error deep}}
    }}
}
catch t
puts $errorInfo
proc u {} {
    set p c
    switch x $p {} x - b {
        set y [

        error deep]
    }
}
catch u
puts $errorInfo
proc v {} {
    set l {a - b {

       error x}}
    switch a $l
}
catch v
puts $errorInfo
if 1 {
    switch a {a - b {
       catch {error x}
       puts $errorInfo
       error y
    }}
}
