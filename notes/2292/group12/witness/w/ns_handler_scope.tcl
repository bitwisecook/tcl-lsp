proc unknown args { return "u:$args" }
namespace eval ns {
    namespace unknown {apply {args {return "nsh:$args"}}}
    proc call {} { nosuch 1 }
}
puts [ns::call]
namespace eval ns { namespace unknown {} }
puts [ns::call]
namespace unknown {apply {args {return "gh:$args"}}}
puts [ns::call]
namespace eval ns::child { proc call {} { nosuch 2 } }
puts [ns::child::call]
namespace delete ns
namespace eval ns { proc call {} { nosuch 3 } }
puts [ns::call]
namespace unknown {}
puts [ns::call]
puts [namespace unknown]
