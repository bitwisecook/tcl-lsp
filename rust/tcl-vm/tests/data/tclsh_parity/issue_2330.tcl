# #2330: runtime/rust: `source -encoding NAME` is parsed and then ignored, so a Latin-1 file is read as raw bytes
source -encoding iso8859-1 latin1.tcl
