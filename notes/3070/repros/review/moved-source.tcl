namespace eval keep {}
namespace eval src { proc format {args} { return mine } ; namespace export format }
namespace eval dst { namespace import ::src::format }
rename ::src::format ::keep::format
namespace delete src
puts [namespace eval dst {format %b 5}]
puts [info commands ::dst::format]
