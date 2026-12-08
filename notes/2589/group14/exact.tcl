oo::class create Browser {
    method StartBrowser {exe address tmpfile} {
        return 0
    }
    method Go {} {
        after 10 [list [self] StartBrowser a b c]
        trace add variable ::v write [list [self object] StartBrowser]
        set cb  [callback StartBrowser a b c]
        set cb2 [mymethod StartBrowser a b c]
        after 10 [namespace code {my StartBrowser a b c}]
        [self object] StartBrowser a b c
    }
}
