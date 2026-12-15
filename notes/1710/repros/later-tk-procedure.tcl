package require Tk 9.1
proc make {} {
    tk attribtable attrs
    attrs pathnames
}
proc tk {args} {return swallowed}
make
