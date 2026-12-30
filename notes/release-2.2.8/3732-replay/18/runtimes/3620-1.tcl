namespace eval a {namespace export *; proc x1 {} {}}
namespace import a::x1
namespace forget x1
puts [info commands x1]
