namespace eval a {namespace export *; proc x1 {} {}}
namespace eval b {namespace import ::a::x1; namespace export *}
namespace eval c {namespace import ::b::x1; namespace forget ::b::x1; puts "[info commands ::c::*]"}
namespace eval d {namespace import ::b::x1; namespace forget ::a::x1; puts "[info commands ::d::*]"}
