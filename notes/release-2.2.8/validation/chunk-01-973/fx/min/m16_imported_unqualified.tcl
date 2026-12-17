namespace eval src {proc p {} {return 1}; namespace export p}
namespace import ::src::p
p
rename p {}
