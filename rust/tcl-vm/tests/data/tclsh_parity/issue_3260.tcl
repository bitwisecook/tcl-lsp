# #3260: Runtimes: `array`, `string`, `info` and `namespace` are not reported as ensembles
foreach c {array dict string info namespace} {puts "$c [namespace ensemble exists $c]"}
puts [catch {namespace ensemble configure array -map} m]
