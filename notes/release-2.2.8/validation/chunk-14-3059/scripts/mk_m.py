import os, subprocess, shutil, sys
from pathlib import Path
sys.argv=[sys.argv[0]]+sys.argv[1:]
RUN = Path(sys.argv[1])
names = {"M1-paren":"acme(prod)corp", "M2-bracket":"cust[acme]", "M3-apos":"bob's lib", "M4-backtick":"bt`x", "M5-angle":"a<b>c", "M6-quote":'q"x', "M7-paren-last":"proj (v2)", "M8-comma-semi":"a,b;c=d&e+f@g$h!i~j*k"}
for lay, dn in names.items():
    K = RUN/"L"/lay
    if K.exists(): shutil.rmtree(K)
    (K/"h").mkdir(parents=True); (K/"w").mkdir(); e = K/dn; (e/"lib").mkdir(parents=True)
    (e/"lib"/"out.tcl").write_text("proc outproc {} { return out }\n")
    subprocess.run(["tclsh8.6"], input="auto_mkindex . out.tcl\n", text=True, cwd=e/"lib", check=True)
    (K/"w"/"main.tcl").write_text(f"lappend auto_path {{{e}/lib}}\nputs [outproc]\n")
