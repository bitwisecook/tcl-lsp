namespace eval src {proc p {} {return 1}; namespace export p}
namespace eval dst {namespace import ::src::p}
dst::p
rename dst::p {}
