namespace eval src { proc p {} {return src}; namespace export p }
namespace eval dst { proc call {} { p } }
proc p {} {return global}
puts [dst::call]
namespace eval dst { namespace import ::src::p }
puts [dst::call]
namespace eval dst { namespace forget ::src::p }
puts [dst::call]
namespace eval dst {
    proc loop {} {
        set r {}
        lappend r [p]
        namespace import ::src::p
        lappend r [p]
        namespace forget ::src::p
        lappend r [p]
    }
}
puts [dst::loop]
puts [dst::loop]
