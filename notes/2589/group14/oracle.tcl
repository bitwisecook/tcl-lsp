oo::class create Browser {
    method StartBrowser {args} { puts "StartBrowser $args"; return 0 }
    method start {args} { puts "start $args"; return 0 }
    method go {m} {
        set ::v 0
        foreach form {self selfobj direct} {
            switch $form {
                self { set script [list [self] $m a] }
                selfobj { set script [list [self object] $m b] }
            }
            if {$form eq "direct"} {
                puts "direct: [catch {[self object] $m c} e] $e"
            } else {
                puts "$form: [catch {uplevel #0 $script} e] $e"
            }
        }
        if {[package vsatisfies [package provide Tcl] 9]} {
            set cb [callback $m d]
            puts "callback: [catch {uplevel #0 $cb} e] $e"
            set cb2 [mymethod $m e]
            puts "mymethod: [catch {uplevel #0 $cb2} e] $e"
        }
    }
}
set b [Browser new]
puts "== [info patchlevel] StartBrowser"
$b go StartBrowser
puts "== start"
$b go start
