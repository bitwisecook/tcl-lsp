import json, subprocess, sys, glob, os
A="/home/user/audit/notes/release-2.2.8/2911"
D="/tmp/claude-0/s/252694261972/scratchpad/validate-05"
P=".claude/skills/tcl-probe/tcl_probe.py"
files=[A+"/repros/exact.tcl"]+sorted(glob.glob(A+"/target-order/*.tcl"))+sorted(glob.glob(A+"/chunk-05/*.tcl"))+sorted(glob.glob(D+"/fx/*.tcl"))
vers=["8.4","8.5","8.6","9.0","9.1"]
out=[]
for f in files:
    short=f.replace(A+"/","").replace(D+"/","")
    tcl={}
    for v in vers:
        r=subprocess.run([os.path.expanduser("~/.local/bin/tclsh"+v),f],capture_output=True,text=True,cwd=D)
        tcl[v]=("rc=%d "%r.returncode)+(r.stdout+r.stderr).strip().splitlines()[-1] if (r.stdout+r.stderr).strip() else "rc=%d"%r.returncode
    cli={}
    for v in vers:
        r=subprocess.run(["python3",P,"diag",f,"--dialect","tcl"+v,"--require-fresh","--show-suppressed","--tcl-bin","target/debug/tcl","--json"],capture_output=True,text=True,cwd="/home/user/rc")
        if r.returncode==2: cli[v]="PROBE_ERR "+r.stderr[-200:]; continue
        j=json.loads(r.stdout)
        w=[(d["line1"],d["col1"]) for d in j["diagnostics"] if d["code"]=="W140" and not d["suppressed"]]
        s=[(d.get("line1"),d.get("col1")) for d in j["diagnostics"] if d["code"]=="W140" and d["suppressed"]]
        cli[v]=" ".join("%d:%d"%p for p in w) or "none"
        if s: cli[v]+=" (suppressed:%s)"%s
    lsp={}
    for v in ["8.6","9.0"]:
        r=subprocess.run(["python3",P,"lsp","diagnostics",f,"--settle","--language-id","tcl"+v,"--require-fresh","--server-bin","target/debug/tcl-lsp-server","--json"],capture_output=True,text=True,cwd="/home/user/rc")
        if r.returncode==2: lsp[v]="PROBE_ERR "+r.stderr[-200:]; continue
        j=json.loads(r.stdout)
        res=j["result"]
        diags=res.get("diagnostics",res) if isinstance(res,dict) else res
        w=[]
        for d in diags:
            if d.get("code")=="W140":
                w.append("%d:%d"%(d["line0"],d["col0"]) if "line0" in d else "%d:%d"%(d["range"]["start"]["line"],d["range"]["start"]["character"]))
        lsp[v]=" ".join(sorted(w)) or "none"
        lsp[v+"_publish"]=res.get("publish") if isinstance(res,dict) else None
    out.append(dict(fixture=short,tclsh=tcl,cli=cli,lsp=lsp))
    print(short, json.dumps(tcl), json.dumps(cli), json.dumps(lsp), flush=True)
json.dump(out,open(D+"/results.json","w"),indent=1)
