oo::class create Browser {
    method StartBrowser {args} { puts "SB $args"; return 0 }
    method go {} {
        after 10 [callback StartBrowser a]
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
set c [$b go]
{*}$c
{*}[$b hand]
after 50 {set done 1}; vwait done
