import os, subprocess
from pathlib import Path
RUN = Path(os.sys.argv[1]); K = RUN/"L"/"K-misc"
import shutil
if K.exists(): shutil.rmtree(K)
(K/"h").mkdir(parents=True); (K/"w").mkdir(); e = K/"ext"; (e/"lib").mkdir(parents=True)
(e/"lib"/"out.tcl").write_text("# outproc: reads /home/alice/secret-project/data.txt for host build01.corp.example\n# author: alice\nproc outproc {} { return out }\nnamespace eval nsx { proc nsproc {a} { return $a } }\nproc dup {} {}\n")
subprocess.run(["tclsh8.6"], input="auto_mkindex . out.tcl\n", text=True, cwd=e/"lib", check=True)
(e/"src.tcl").write_text("proc srcproc {a b} { return $a }\nproc dup {} {}\n")
(K/"w"/"main.tcl").write_text(f"""lappend auto_path {{{e}/lib}}
set d [file dirname [info script]]
source [file join $d .. ext src.tcl]
source $d/../ext/src.tcl
namespace import ::nsx::nsproc
puts [outproc 1 2 3]
srcproc 1
nsproc 1 2
proc dup {{}} {{}}
""")
print(K)
