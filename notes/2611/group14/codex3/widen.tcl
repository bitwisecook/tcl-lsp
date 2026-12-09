namespace eval tool { proc work {} { return 1 }; namespace export wo*; namespace ensemble create }
proc widen {} { namespace eval tool { namespace export * } }
puts [tool work]
