proc original {old} {return orig}
rename original moved
namespace eval n {proc moved {new extra} {}; rename ::n::moved {}; puts [moved 1]}
