# The traces of methods with and without a filter.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
oo::class create EF {method f args {next {*}$args }; filter f;  method e0 {} { my eval }; method e1 {} {error x}; method e2 {} {my e1}}
EF create ef
foreach s {e0 e1 e2} {catch {ef $s}; puts $errorInfo\n}
oo::class create EG {method e0 {} { my eval }; method e1 {} {error x}; method e2 {} {my e1}}
EG create eg
foreach s {e0 e1 e2} {catch {eg $s}; puts $errorInfo\n}
