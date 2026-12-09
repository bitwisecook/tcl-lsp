namespace eval tool {
    proc work {} { return w }
    namespace export *
    namespace ensemble create -map {work ::tool::work}
}
