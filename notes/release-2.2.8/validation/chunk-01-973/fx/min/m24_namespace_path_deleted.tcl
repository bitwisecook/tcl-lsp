namespace eval p {proc h {} {return 1}}
namespace eval a {namespace path ::p}
rename ::p::h {}
namespace eval a {h}
