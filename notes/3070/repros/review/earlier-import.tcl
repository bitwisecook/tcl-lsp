proc original {old} { return original }
rename original moved
namespace eval lib { proc moved {new extra} { return lib } ; namespace export moved }
namespace eval n { namespace import ::lib::* ; puts [moved 1 2] ; puts [namespace origin moved] }
