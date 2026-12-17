namespace eval ::a {
    proc helper {} { return 1 }
}
rename ::a::helper {}
namespace eval ::a {
    proc caller {} { helper }
}
