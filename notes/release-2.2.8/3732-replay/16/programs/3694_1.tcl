namespace eval ::testing {
 namespace eval abc {proc xyz {} {}}
 namespace eval def {proc xyz {} {}}
 trace add command abc::xyz delete "namespace delete ::testing::def {}; #"
 trace add command def::xyz delete "namespace delete ::testing::abc {}; #"
}
puts [catch {namespace delete ::testing} m]:$m
