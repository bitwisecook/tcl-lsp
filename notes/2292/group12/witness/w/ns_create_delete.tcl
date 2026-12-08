namespace eval a { proc f {} {return global-a} }
namespace eval ns { proc call {} { a::f } }
puts [ns::call]
namespace eval ns::a { proc f {} {return ns-a} }
puts [ns::call]
namespace delete ns::a
puts [ns::call]
namespace eval ns {
    proc loop {} {
        set r {}
        lappend r [a::f]
        namespace eval ::ns::a { proc f {} {return ns-a} }
        lappend r [a::f]
        namespace delete ::ns::a
        lappend r [a::f]
    }
}
puts [ns::loop]
puts [ns::loop]
