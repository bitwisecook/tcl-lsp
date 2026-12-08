lappend auto_path [file normalize tmp/tcllib-2.0/modules]
puts [package require oo::util]
oo::class create Browser {
    method StartBrowser {args} { puts "SB $args"; return 0 }
    method go {} {
        set cb2 [mymethod StartBrowser a]
        uplevel #0 $cb2
    }
}
[Browser new] go
