import os,re,sys
SRC="/home/user/tcl-lsp/rust/tcl-compiler/src/"
def modfile(segs):
    base=SRC+"/".join(segs)
    for c in (base+".rs",base+"/mod.rs"):
        if os.path.exists(c): return c
out=[]
def walk(segs):
    f=modfile(segs)
    if not f: return
    t=open(f).read()
    for m in re.finditer(r"^pub mod (\w+)\s*;",t,re.M):
        out.append("::".join(segs+[m.group(1)])); walk(segs+[m.group(1)])
for top in ("optimiser","registry_invocation"):
    out.append(top); walk([top])
print(" ".join(sorted(out)))
