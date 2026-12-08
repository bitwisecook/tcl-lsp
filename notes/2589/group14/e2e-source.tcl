# tcl-dialect: tcl9.0
oo::class create Browser {
    method StartBrowser {args} { return 0 }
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
