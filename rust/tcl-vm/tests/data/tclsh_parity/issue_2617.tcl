# #2617: tclvm: namespace eval absorbs return from the enclosing procedure
proc p {} {namespace eval n {return inner}; return outer}; puts [p]
