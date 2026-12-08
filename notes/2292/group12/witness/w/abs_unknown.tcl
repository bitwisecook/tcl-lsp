# The default unknown handler is ::unknown, resolved absolutely (C: TEOV_NotFound
# / 8.4 TclEvalObjvInternal "::unknown"), not `unknown` from the current namespace.
proc ::unknown args { return "global:$args" }
namespace eval ns {
    proc unknown args { return "ns:$args" }
    puts [nosuch 1]
}
proc ns::p {} { nosuch 2 }
puts [ns::p]
puts [namespace eval ns {namespace unknown}]
