lappend auto_path [file normalize tmp/tcllib-2.0/modules]
package require oo::util
oo::class create Browser {
    method StartBrowser {args} { puts "SB $args"; return 0 }
    method go {} {
        set cb [mymethod StartBrowser b]
        after 10 $cb
        set cb2 [callback StartBrowser c]
        return $cb2
    }
    method hand {} {
        return [mymethod StartBrowser d]
    }
}
set b [Browser new]
{*}[$b hand]
puts [catch {$b go} msg]:$msg
